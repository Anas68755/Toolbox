//! Network tools: the parallel TCP port scanner and the general HTTP client —
//! same limits, formats and guards as the original (12 s timeout, http/https
//! only, 200 000-character body cap).

use std::collections::HashMap;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

pub const APP_USER_AGENT: &str = "Ultimate Toolbox";
pub const NET_TIMEOUT: Duration = Duration::from_secs(12);
pub const MAX_PORTS: usize = 20_000;
pub const MAX_BODY_CHARS: usize = 200_000;

/// Port → service name map shown next to open ports (the original's list).
pub const COMMON_PORTS: [(u16, &str); 33] = [
    (20, "ftp-data"), (21, "ftp"), (22, "ssh"), (23, "telnet"), (25, "smtp"),
    (53, "dns"), (67, "dhcp"), (80, "http"), (110, "pop3"), (123, "ntp"),
    (135, "msrpc"), (139, "netbios"), (143, "imap"), (161, "snmp"),
    (389, "ldap"), (443, "https"), (445, "smb"), (465, "smtps"),
    (587, "submission"), (993, "imaps"), (995, "pop3s"), (1433, "mssql"),
    (1521, "oracle"), (2049, "nfs"), (3306, "mysql"), (3389, "rdp"),
    (5432, "postgres"), (5555, "adb"), (6379, "redis"), (8080, "http-alt"),
    (8443, "https-alt"), (9200, "elasticsearch"), (27017, "mongodb"),
];

pub fn port_name(port: u16) -> &'static str {
    COMMON_PORTS.iter()
        .find(|(p, _)| *p == port)
        .map(|(_, name)| *name)
        .unwrap_or("")
}

/// Parse "a-b" (or a single port) into the clamped inclusive range.
pub fn parse_port_range(range: &str) -> Result<(u16, u16), String> {
    let range = range.trim();
    if range.is_empty() {
        return Err("host required".into());
    }
    let (a, b) = match range.split_once('-') {
        Some((a, b)) => (a, b),
        None => (range, range),
    };
    let lo_raw: u32 = a.trim().parse().map_err(|_| "invalid range".to_string())?;
    let hi_raw: u32 = if b.trim().is_empty() {
        lo_raw
    } else {
        b.trim().parse().map_err(|_| "invalid range".to_string())?
    };
    let lo = lo_raw.max(1).min(65535) as u16;
    let hi = hi_raw.max(1).min(65535) as u16;
    if lo > hi {
        return Err("invalid range".into());
    }
    Ok((lo, hi))
}

fn probe(host: &str, port: u16, timeout: Duration) -> bool {
    // Python's `connect_ex(...) == 0` → open; every other outcome is closed.
    match format!("{host}:{port}").parse() {
        Ok(addr) => TcpStream::connect_timeout(&addr, timeout).is_ok(),
        Err(_) => false,
    }
}

/// The full scan report. `stop` flips to true from the UI's Stop button.
pub fn port_scan(host: &str, range: &str, stop: Arc<AtomicBool>) -> Result<String, String> {
    let host = host.trim();
    if host.is_empty() {
        return Err("host required".into());
    }
    // Reject anything that is not a bare host: no URLs, no schemes.
    if host.contains("://") || host.contains('/') || host.contains(' ') {
        return Err("invalid host".into());
    }
    let (lo, hi) = parse_port_range(range)?;
    let total = (hi as usize) - (lo as usize) + 1;
    if total > MAX_PORTS {
        return Err("range too wide (max 20000 ports)".into());
    }
    let found = Arc::new(std::sync::Mutex::new(Vec::new()));
    let done = Arc::new(AtomicUsize::new(0));
    let next = Arc::new(std::sync::Mutex::new(lo));
    let workers = (total / 4).clamp(32, 300).min(total);
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let host = host.to_string();
        let found = Arc::clone(&found);
        let done = Arc::clone(&done);
        let next = Arc::clone(&next);
        let stop = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            loop {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let port = {
                    let mut guard = next.lock().unwrap_or_else(|e| e.into_inner());
                    if *guard > hi {
                        return;
                    }
                    let port = *guard;
                    *guard += 1;
                    port
                };
                if probe(&host, port, Duration::from_millis(500)) {
                    found.lock().unwrap_or_else(|e| e.into_inner())
                        .push(format!("  {port:>6}  OPEN   {}", port_name(port)));
                }
                done.fetch_add(1, Ordering::Relaxed);
            }
        });
        handles.push(handle);
    }
    for handle in handles {
        let _ = handle.join();
    }
    let mut open = found.lock().unwrap_or_else(|e| e.into_inner()).clone();
    open.sort();
    let scanned = done.load(Ordering::Relaxed);
    if stop.load(Ordering::Relaxed) {
        return Ok(format!("{}\n\n⏹ stopped at {scanned}/{total}", open.join("\n")));
    }
    Ok(if open.is_empty() {
        format!("no open ports found\n\n✓ scanned {total} ports in parallel")
    } else {
        format!("{}\n\n✓ scanned {total} ports in parallel", open.join("\n"))
    })
}

// ─── Shared HTTP plumbing ────────────────────────────────────────────────────

pub fn build_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(APP_USER_AGENT)
        .timeout(NET_TIMEOUT)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Scheme guard like the original's `_require_http`.
pub fn require_http(url: &str) -> Result<(), String> {
    let lowered = url.trim().to_lowercase();
    let scheme = lowered.split("://").next().unwrap_or("");
    if lowered.starts_with("http://") || lowered.starts_with("https://") {
        return Ok(());
    }
    let _ = scheme;
    Err("only http:// and https:// URLs are allowed".into())
}

pub async fn http_request(
    client: &reqwest::Client,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&str>,
) -> Result<(u16, String, Vec<(String, String)>), String> {
    require_http(url)?;
    let method_req = reqwest::Method::from_bytes(method.to_uppercase().as_bytes())
        .map_err(|_| format!("unknown method: {method}"))?;
    let mut req = client.request(method_req, url.trim());
    for (key, value) in headers {
        req = req.header(key, value);
    }
    let has_body = body.is_some_and(|b| !b.is_empty())
        && !matches!(method.to_uppercase().as_str(), "GET" | "HEAD");
    if has_body {
        req = req.body(body.unwrap_or("").to_string());
    }
    let resp = req.send().await.map_err(|e| {
        if e.is_timeout() {
            "request timed out".to_string()
        } else {
            e.to_string()
        }
    })?;
    let code = resp.status().as_u16();
    let resp_headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    Ok((code, text, resp_headers))
}

/// GET that expects JSON — `HTTP {code}` on failures, like `http_json`.
pub async fn http_json(
    client: &reqwest::Client,
    url: &str,
    headers: &[(String, String)],
) -> Result<Value, String> {
    let (code, text, _) = http_request(client, "GET", url, headers, None).await?;
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))
}

/// GET that returns the raw body (dictionary, countries, wiki, holidays, is.gd).
pub async fn http_get_text(
    client: &reqwest::Client,
    url: &str,
) -> Result<(u16, String), String> {
    let (code, text, _) = http_request(client, "GET", url, &[], None).await?;
    Ok((code, text))
}

/// Parse "Key: value" header lines (invalid lines are skipped, like the original).
pub fn parse_header_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            let key = key.trim();
            if key.is_empty() {
                return None;
            }
            Some((key.to_string(), value.trim().to_string()))
        })
        .collect()
}

pub const INTERESTING_HEADERS: [&str; 6] = [
    "Content-Type", "Content-Length", "Date", "Server", "Cache-Control", "Location",
];

fn pretty_json(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

/// The HTTP Client report: `HTTP {code}`, interesting headers, then the body
/// (pretty-printed when JSON, capped at 200 000 chars, hidden for HEAD).
pub fn http_client_report(
    method: &str,
    code: u16,
    headers: &[(String, String)],
    body: &str,
) -> String {
    let header_map: HashMap<&str, &str> = headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let mut lines = vec![format!("HTTP {code}")];
    for key in INTERESTING_HEADERS {
        if let Some(value) = header_map.get(key) {
            lines.push(format!("{key}: {value}"));
        }
    }
    lines.push(String::new());
    if method.to_uppercase() == "HEAD" {
        return lines.join("\n");
    }
    let body_out = pretty_json(body).unwrap_or_else(|| body.to_string());
    let truncated: String = body_out.chars().take(MAX_BODY_CHARS).collect();
    lines.join("\n") + &truncated
}

/// The HTTP Client entry point used by the UI command.
pub async fn http_client_send(
    client: &reqwest::Client,
    method: &str,
    url: &str,
    headers_text: &str,
    body: &str,
) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("URL required".into());
    }
    let headers = parse_header_lines(headers_text);
    let (code, text, resp_headers) =
        http_request(client, method, url, &headers, Some(body)).await?;
    Ok(http_client_report(method, code, &resp_headers, &text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn port_range_parsing_matches_the_original() {
        assert_eq!(parse_port_range("1-1024").unwrap(), (1, 1024));
        assert_eq!(parse_port_range("80").unwrap(), (80, 80));
        assert_eq!(parse_port_range("  100-50 ").unwrap_err(), "invalid range");
        assert_eq!(parse_port_range("").unwrap_err(), "host required");
        assert_eq!(parse_port_range("abc").unwrap_err(), "invalid range");
        // Clamped to 1..65535 like the original.
        assert_eq!(parse_port_range("0-70000").unwrap(), (1, 65535));
        let (lo, hi) = parse_port_range("1-99999999").unwrap();
        assert_eq!(hi, 65535);
        assert!(hi as usize - lo as usize + 1 > MAX_PORTS, "full range is too wide");
    }

    #[test]
    fn port_scan_probes_localhost_correctly() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let report = port_scan("127.0.0.1", &format!("{port}-{port}"), Arc::clone(&stop)).unwrap();
        assert!(report.contains(&format!("  {port:>6}  OPEN")), "{report}");
        assert!(report.contains("✓ scanned 1 ports in parallel"));
        // A closed port on localhost reports no open ports.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed.local_addr().unwrap().port();
        drop(closed); // free the port so nothing listens there
        std::thread::sleep(Duration::from_millis(50));
        let report = port_scan("127.0.0.1", &format!("{closed_port}-{closed_port}"), Arc::clone(&stop)).unwrap();
        assert!(report.starts_with("no open ports found"), "{report}");
        assert!(port_scan("", "1-10", Arc::clone(&stop)).is_err());
        assert!(port_scan("127.0.0.1", "500-100", Arc::clone(&stop)).is_err());
        assert_eq!(
            port_scan("127.0.0.1", "1-65535", Arc::clone(&stop)).unwrap_err(),
            "range too wide (max 20000 ports)"
        );
        assert!(port_scan("http://evil.example", "1-10", Arc::clone(&stop)).is_err(), "no URLs");
        // The stop flag short-circuits the report.
        let stop2 = Arc::new(AtomicBool::new(true));
        let report = port_scan("127.0.0.1", "1-100", Arc::clone(&stop2)).unwrap();
        assert!(report.contains("⏹ stopped at"), "{report}");
    }

    #[test]
    fn port_names_cover_the_common_map() {
        assert_eq!(port_name(22), "ssh");
        assert_eq!(port_name(443), "https");
        assert_eq!(port_name(27017), "mongodb");
        assert_eq!(port_name(19999), "");
        assert_eq!(COMMON_PORTS.len(), 33);
    }

    #[test]
    fn header_line_parsing_and_reports() {
        let headers = parse_header_lines("Accept: application/json\nBad-Line\n: empty\nX-A : 1");
        assert_eq!(headers.len(), 2, "invalid lines skipped");
        assert_eq!(headers[0], ("Accept".into(), "application/json".into()));
        assert_eq!(headers[1], ("X-A".into(), "1".into()));
        assert!(parse_header_lines("no colon here").is_empty());

        let resp = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Server".to_string(), "gunicorn".to_string()),
            ("X-Ignored".to_string(), "1".to_string()),
        ];
        let report = http_client_report("GET", 200, &resp, r#"{"a":1}"#);
        assert!(report.starts_with("HTTP 200\n"), "{report}");
        assert!(report.contains("Content-Type: application/json"));
        assert!(report.contains("Server: gunicorn"));
        assert!(!report.contains("X-Ignored"));
        assert!(report.contains("\"a\": 1"), "body pretty-printed: {report}");

        let head = http_client_report("HEAD", 200, &resp, "{\"a\":1}");
        assert!(head.ends_with("\n"), "HEAD hides the body: {head:?}");
        assert!(!head.contains("\"a\""));

        let long_body = "x".repeat(MAX_BODY_CHARS + 5000);
        let capped = http_client_report("GET", 200, &[], &long_body);
        assert!(capped.chars().count() <= MAX_BODY_CHARS + 40, "body capped at 200k");
    }

    #[test]
    fn scheme_guard_blocks_non_http_urls() {
        assert!(require_http("https://api.github.com").is_ok());
        assert!(require_http("http://localhost:8080").is_ok());
        assert_eq!(
            require_http("file:///etc/passwd").unwrap_err(),
            "only http:// and https:// URLs are allowed"
        );
        assert!(require_http("ftp://x").is_err());
        assert!(require_http("gopher://old").is_err());
    }

    #[tokio::test]
    #[ignore = "live network — run with --ignored to verify connectivity"]
    async fn live_http_request_round_trip() {
        let client = build_client();
        let (code, body, headers) = http_request(&client, "GET", "https://example.com", &[], None)
            .await
            .unwrap();
        assert_eq!(code, 200);
        assert!(body.contains("Example Domain"));
        assert!(headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")));
        let report = http_client_send(&client, "GET", "https://example.com", "", "").await.unwrap();
        assert!(report.starts_with("HTTP 200"));
    }
}
