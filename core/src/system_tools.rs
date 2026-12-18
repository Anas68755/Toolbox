//! System tools: system report, process manager, network info, DNS lookup,
//! HTTP headers and time zones. Same reports as the original Python tools;
//! DNS uses the system resolver plus Google DNS's JSON API (DoH) for
//! canonical names and reverse entries.

use std::collections::{BTreeMap, BTreeSet};
use chrono::offset::Offset as _;
use chrono::TimeZone as _;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sysinfo::{Networks, Pid, ProcessesToUpdate, Signal, System};

use crate::util::{human_size, human_time, run_cmd};

pub const NET_TIMEOUT_SECS: u64 = 12;
const USER_AGENT: &str = "Ultimate Toolbox Pro";

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(NET_TIMEOUT_SECS))
        .build()
        .map_err(|e| e.to_string())
}

fn heading(title: &str) -> String {
    let line = "=".repeat(52);
    format!("{line}\n {title}\n{line}")
}

/// The System Information report, section by section like the original.
/// (The original also showed the battery via psutil; sysinfo 0.40 has no
/// battery reader, so that section is omitted.)
pub fn system_report(data_dir: &str) -> Result<String, String> {
    let mut sys = System::new().map_err(|e| e.to_string())?;
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    std::thread::sleep(Duration::from_millis(250));
    sys.refresh_cpu_usage();

    let mut lines = vec![
        heading("SYSTEM"),
        format!(
            " OS         : {} {} ({})",
            System::name().unwrap_or_else(|_| "unknown".into()),
            System::os_version().unwrap_or_default(),
            System::kernel_version().unwrap_or_default(),
        ),
        format!(
            " Machine    : {}  |  {}",
            System::cpu_arch(),
            sys.cpus().first().map(|cpu| cpu.brand()).unwrap_or("n/a"),
        ),
        format!(" Hostname   : {}", System::host_name().unwrap_or_default()),
        String::from(" Backend    : Rust + Tauri 2"),
        format!(" App dir    : {data_dir}"),
    ];

    lines.push(String::new());
    lines.push(heading("CPU"));
    lines.push(format!(" Cores      : {} logical", sys.cpus().len()));
    lines.push(format!(" Usage      : {:.1}%", sys.global_cpu_usage()));
    if let Some(freq) = sys.cpus().first().map(|cpu| cpu.frequency()).filter(|f| *f > 0) {
        lines.push(format!(" Frequency  : {freq} MHz"));
    }

    lines.push(String::new());
    lines.push(heading("MEMORY"));
    let (total, used, avail) = (sys.total_memory(), sys.used_memory(), sys.available_memory());
    let pct = if total > 0 { used as f64 / total as f64 * 100.0 } else { 0.0 };
    lines.push(format!(
        " RAM        : {} / {} ({:.1}%)",
        human_size(used as f64),
        human_size(total as f64),
        pct
    ));
    lines.push(format!(" Available  : {}", human_size(avail as f64)));
    lines.push(format!(
        " Swap       : {} / {}",
        human_size(sys.used_swap() as f64),
        human_size(sys.total_swap() as f64)
    ));

    lines.push(String::new());
    lines.push(heading("DISKS"));
    if let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() {
        for disk in disks.iter() {
            let (all, free) = (disk.total_space(), disk.available_space());
            let used = all.saturating_sub(free);
            let pct = if all > 0 { used as f64 / all as f64 * 100.0 } else { 0.0 };
            lines.push(format!(
                " {:<16} {:<8} {} / {} ({:.1}%)  → {}",
                disk.name().to_string_lossy(),
                disk.file_system().to_string_lossy(),
                human_size(used as f64),
                human_size(all as f64),
                pct,
                disk.mount_point().display(),
            ));
        }
    }

    let boot = System::boot_time().unwrap_or(0);
    lines.push(String::new());
    lines.push(format!(
        " Boot time  : {}",
        chrono::DateTime::from_timestamp(boot as i64, 0)
            .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| boot.to_string()),
    ));
    let uptime = System::uptime().unwrap_or(0);
    lines.push(format!(" Uptime     : {}", human_time(uptime)));
    Ok(lines.join("\n"))
}

#[derive(Debug, Serialize)]
pub struct ProcRow {
    pub pid: u32,
    pub name: String,
    pub user: String,
    pub cpu: f32,
    pub mem: u64,
}

/// Process list with the original's filter (name or PID) and sort keys.
/// The list is refreshed twice so the CPU column has a real sample.
pub fn list_processes(filter: &str, sort_by: &str) -> Result<Vec<ProcRow>, String> {
    let mut sys = System::new().map_err(|e| e.to_string())?;
    sys.refresh_processes(ProcessesToUpdate::All, true);
    std::thread::sleep(Duration::from_millis(250));
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let query = filter.trim().to_lowercase();
    let mut rows: Vec<ProcRow> = Vec::new();
    for (pid, process) in sys.processes().iter() {
        let name = process.name().to_string_lossy();
        if !query.is_empty() && query != pid.to_string() && !name.to_lowercase().contains(&query) {
            continue;
        }
        rows.push(ProcRow {
            pid: pid.as_u32(),
            name: name.chars().take(40).collect(),
            user: process
                .user_id()
                .map(|u| u.to_string())
                .unwrap_or_else(|| "?".into())
                .chars()
                .take(16)
                .collect(),
            cpu: process.cpu_usage(),
            mem: process.memory(),
        });
    }
    match sort_by {
        "name" => rows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        "pid" => rows.sort_by_key(|row| row.pid),
        "memory" => rows.sort_by_key(|row| std::cmp::Reverse(row.mem)),
        "cpu" | _ => rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu)),
    }
    Ok(rows)
}

/// Terminate a process; if it is still alive after 3 seconds, kill it
/// (the original's terminate → wait → kill escalation).
pub fn kill_process(pid: u32) -> Result<String, String> {
    let mut sys = System::new().map_err(|e| e.to_string())?;
    sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), false);
    let process = sys
        .process(Pid::from_u32(pid))
        .ok_or_else(|| format!("no such process: {pid}"))?;
    let graceful = process.kill_with(Signal::Term).is_some();
    std::thread::sleep(Duration::from_secs(3));
    sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), false);
    if let Some(process) = sys.process(Pid::from_u32(pid)) {
        process.kill(); // escalate: the process ignored the termination request
    }
    Ok(format!(
        "terminated {pid}{}",
        if graceful { "" } else { " (forced: signals are not supported here)" }
    ))
}

#[derive(Debug, Serialize)]
pub struct InterfaceInfo {
    pub name: String,
    pub ips: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct NetworkInfo {
    pub hostname: String,
    pub local_ip: String,
    pub interfaces: Vec<InterfaceInfo>,
    pub sent: u64,
    pub recv: u64,
}

/// Local network facts: hostname, best local IP, interfaces with IPv4/IPv6
/// addresses and total traffic counters.
pub fn network_info() -> NetworkInfo {
    let local_ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("8.8.8.8:80")?;
            socket.local_addr()
        })
        .map(|addr: SocketAddr| addr.ip().to_string())
        .unwrap_or_else(|_| "n/a".into());

    let mut by_name: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for iface in if_addrs::get_if_addrs().unwrap_or_default() {
        let ip = iface.ip().to_string();
        by_name.entry(iface.name).or_default().insert(ip);
    }
    // A loopback interface with a single address is noise for the user.
    let interfaces: Vec<InterfaceInfo> = by_name
        .into_iter()
        .filter(|(name, ips)| !(name == "lo" || name == "lo0") || ips.len() > 1)
        .map(|(name, ips)| InterfaceInfo { name, ips: ips.into_iter().collect() })
        .collect();

    let (mut sent, mut recv) = (0u64, 0u64);
    if let Ok(networks) = Networks::new_with_refreshed_list() {
        for (_, data) in networks.iter() {
            sent += data.total_transmitted();
            recv += data.total_received();
        }
    }
    NetworkInfo {
        hostname: System::host_name().unwrap_or_default(),
        local_ip,
        interfaces,
        sent,
        recv,
    }
}

/// Public IP as reported by api.ipify.org (the original's endpoint).
pub fn public_ip() -> Result<String, String> {
    let body = client()?.get("https://api.ipify.org?format=json").send()
        .map_err(|e| e.to_string())?
        .text()
        .map_err(|e| e.to_string())?;
    let ip = serde_json::from_str::<serde_json::Value>(&body)
        .map_err(|e| e.to_string())?
        .get("ip")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string();
    Ok(ip)
}

/// System ping, four packets, like the original.
pub fn ping(host: &str) -> String {
    let host = host.trim();
    if host.is_empty() {
        return "host required".into();
    }
    let flag = if cfg!(windows) { "-n" } else { "-c" };
    let (_, output) = run_cmd(&["ping", flag, "4", host], 20);
    output
}

/// One DNS JSON answer record of Google's DoH API.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct DohAnswer {
    name: String,
    #[serde(default)]
    data: String,
    #[serde(default)]
    r#type: u16,
}

#[derive(Debug, Deserialize)]
struct DohResponse {
    #[serde(default)]
    answer: Vec<DohAnswer>,
}

fn doh_query(name: &str, r#type: &str) -> Option<Vec<DohAnswer>> {
    let client = client().ok()?;
    let url = format!("https://dns.google/resolve?name={}&type={}", url_encode(name), r#type);
    let body = client.get(url).send().ok()?.text().ok()?;
    serde_json::from_str::<DohResponse>(&body).ok().map(|response| response.answer)
}

fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// DNS lookup: IPv4/IPv6 addresses (system resolver, extended by DoH answers),
/// the canonical name and the reverse name. Canonical and reverse are skipped
/// when the DoH API is unreachable.
pub fn dns_lookup(host: &str) -> String {
    let host = host.trim();
    if host.is_empty() {
        return "✗ domain or IP required".into();
    }
    let mut lines = Vec::new();
    let mut v4: BTreeSet<String> = BTreeSet::new();
    let mut v6: BTreeSet<String> = BTreeSet::new();
    if let Ok(addrs) = (host, 0u16).to_socket_addrs() {
        for addr in addrs {
            match addr {
                SocketAddr::V4(a) => {
                    v4.insert(a.ip().to_string());
                }
                SocketAddr::V6(a) => {
                    v6.insert(a.ip().to_string());
                }
            }
        }
    }

    if let Some(answers) = doh_query(host, "A") {
        for record in answers.iter().filter(|a| a.r#type == 1) {
            v4.insert(record.data.trim().trim_end_matches('.').to_string());
        }
        if let Some(cname) = answers.iter().find(|a| a.r#type == 5) {
            let canonical = cname.data.trim().trim_end_matches('.');
            if !canonical.is_empty() && canonical != host {
                lines.push(format!(" Canonical : {canonical}"));
            }
        }
    }
    if v6.is_empty() {
        if let Some(answers) = doh_query(host, "AAAA") {
            for record in answers.iter().filter(|a| a.r#type == 28) {
                v6.insert(record.data.trim().trim_end_matches('.').to_string());
            }
        }
    }
    for (kind, set) in [("IPv4", &v4), ("IPv6", &v6)] {
        if !set.is_empty() {
            let list: Vec<String> = set.iter().cloned().collect();
            lines.push(format!(" {kind:<9} : {}", list.join(", ")));
        }
    }
    if v4.is_empty() && v6.is_empty() {
        lines.push(format!(" A lookup failed: cannot resolve {host}"));
    }

    if let Some(arpa) = reverse_name(host) {
        if let Some(answers) = doh_query(&arpa, "PTR") {
            if let Some(ptr) = answers.iter().find(|a| a.r#type == 12) {
                lines.push(format!(" Reverse   : {}", ptr.data.trim().trim_end_matches('.')));
            }
        }
    }
    lines.join("\n")
}

/// `1.2.3.4` → `4.3.2.1.in-addr.arpa`; IPv6 → nibble format.
fn reverse_name(host: &str) -> Option<String> {
    let ip: std::net::IpAddr = host.parse().ok()?;
    Some(match ip {
        std::net::IpAddr::V4(v4) => {
            let octets: Vec<String> = v4.octets().iter().rev().map(|o| o.to_string()).collect();
            format!("{}.in-addr.arpa", octets.join("."))
        }
        std::net::IpAddr::V6(v6) => {
            let nibbles: Vec<String> = v6
                .octets()
                .iter()
                .flat_map(|byte| [byte >> 4, byte & 0x0F])
                .map(|n| format!("{n:x}"))
                .rev()
                .collect();
            format!("{}.ip6.arpa", nibbles.join("."))
        }
    })
}

/// Inspect a URL's response headers (GET, redirects followed, like urllib).
pub fn http_headers(url: &str) -> Result<String, String> {
    let mut url = url.trim().to_string();
    if !url.starts_with("http") {
        url = format!("https://{url}");
    }
    let response = client()?.get(&url).send().map_err(|e| e.to_string())?;
    let status = response.status();
    let final_url = response.url().to_string();
    let mut lines = vec![
        format!(" Status : {} {}", status.as_u16(), status.canonical_reason().unwrap_or("")),
        format!(" URL    : {final_url}"),
        String::new(),
    ];
    for (name, value) in response.headers().iter() {
        lines.push(format!(
            " {:<28}: {}",
            name.as_str(),
            value.to_str().unwrap_or("<binary>")
        ));
    }
    Ok(lines.join("\n"))
}

/// The ten zones the original shows in the world clock.
pub const COMMON_ZONES: [&str; 10] = [
    "UTC",
    "Europe/Istanbul",
    "Europe/London",
    "Africa/Cairo",
    "Asia/Dubai",
    "Asia/Riyadh",
    "Asia/Tokyo",
    "America/New_York",
    "America/Los_Angeles",
    "Australia/Sydney",
];

/// Every IANA time zone (chrono-tz bundles the same database as Python's zoneinfo).
pub fn timezone_list() -> Vec<String> {
    let mut zones: Vec<String> =
        chrono_tz::TZ_VARIANTS.iter().map(|z| z.name().to_string()).collect();
    zones.sort();
    let mut pool: Vec<String> = COMMON_ZONES.iter().map(|z| z.to_string()).collect();
    pool.extend(zones.into_iter().filter(|z| !COMMON_ZONES.contains(&z.as_str())));
    pool
}

/// Convert a `YYYY-MM-DD HH:MM` time between two zones, with a world clock.
pub fn tz_convert(from: &str, to: &str, when: &str) -> Result<String, String> {
    let from_tz: chrono_tz::Tz = from.parse().map_err(|_| format!("unknown zone: {from}"))?;
    let to_tz: chrono_tz::Tz = to.parse().map_err(|_| format!("unknown zone: {to}"))?;
    let naive = chrono::NaiveDateTime::parse_from_str(when.trim(), "%Y-%m-%d %H:%M")
        .map_err(|e| format!("bad datetime (YYYY-MM-DD HH:MM): {e}"))?;
    let a = match from_tz.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => dt,
        chrono::LocalResult::Ambiguous(dt, _) => dt,
        chrono::LocalResult::None => {
            return Err(format!("this time does not exist in {from} (DST change)"));
        }
    };
    let b = a.with_timezone(&to_tz);
    let diff = (b.offset().fix().local_minus_utc() - a.offset().fix().local_minus_utc()) as f64
        / 3600.0;
    let mut lines = vec![
        format!(" {:<26} {} (UTC{})", from, a.format("%Y-%m-%d %H:%M %Z"), a.format("%z")),
        format!(" {:<26} {} (UTC{})", to, b.format("%Y-%m-%d %H:%M %Z"), b.format("%z")),
        format!(" Difference {:<15} {:+.1} h", "", diff),
        String::new(),
        String::from(" World clock:"),
    ];
    for zone in COMMON_ZONES {
        let tz: chrono_tz::Tz = zone.parse().map_err(|_| format!("unknown zone: {zone}"))?;
        lines.push(format!(
            "   {:<24} {}",
            zone,
            a.with_timezone(&tz).format("%H:%M  %a %d %b")
        ));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_report_has_all_sections() {
        let report = system_report(".").unwrap();
        for title in ["SYSTEM", "CPU", "MEMORY", "DISKS", "Boot time", "Uptime"] {
            assert!(report.contains(title), "missing {title}");
        }
        assert!(report.contains("Cores      :"));
    }

    #[test]
    fn process_list_is_sorted_and_filtered() {
        let rows = list_processes("", "pid").unwrap();
        assert!(!rows.is_empty(), "at least this test process is running");
        assert!(rows.windows(2).all(|w| w[0].pid <= w[1].pid));
        let filtered = list_processes("definitely-not-a-real-process-name", "pid").unwrap();
        assert!(filtered.is_empty());
        let by_mem = list_processes("", "memory").unwrap();
        assert!(by_mem.windows(2).all(|w| w[0].mem >= w[1].mem));
    }

    #[test]
    fn kill_process_reports_unknown_pid() {
        assert!(kill_process(4_000_000).is_err());
    }

    #[test]
    fn network_info_collects_facts() {
        let info = network_info();
        assert!(!info.local_ip.is_empty());
        assert!(!info.hostname.is_empty());
    }

    #[test]
    fn dns_lookup_resolves_localhost() {
        let report = dns_lookup("localhost");
        assert!(report.contains("127.0.0.1") || report.contains("::1"), "{report}");
        assert!(dns_lookup("").contains("required"));
    }

    #[test]
    fn reverse_name_builds_the_arpa_form() {
        assert_eq!(reverse_name("1.2.3.4").unwrap(), "4.3.2.1.in-addr.arpa");
        let v6 = reverse_name("2001:db8::1").unwrap();
        assert!(v6.ends_with("8.b.d.0.1.0.0.2.ip6.arpa"), "{v6}");
        assert!(v6.starts_with("1.0."), "{v6}");
        assert_eq!(v6.matches('.').count(), 32 + 1, "32 nibbles + ip6.arpa");
    }

    #[test]
    fn timezone_conversion_is_correct() {
        let zones = timezone_list();
        assert!(zones.contains(&"UTC".to_string()));
        assert!(zones.contains(&"Europe/Istanbul".to_string()));
        let report = tz_convert("UTC", "Europe/Istanbul", "2024-01-15 12:00").unwrap();
        assert!(report.contains("15:00"), "UTC+3 in winter: {report}");
        assert!(report.contains("Difference") && report.contains("+3.0 h"));
        assert!(report.contains("World clock"));
        assert!(tz_convert("UTC", "Nowhere/None", "2024-01-15 12:00").is_err());
        assert!(tz_convert("UTC", "Europe/Istanbul", "not-a-date").is_err());
    }

    #[test]
    fn tz_stays_at_three_hours_in_summer() {
        let report = tz_convert("UTC", "Europe/Istanbul", "2024-07-15 12:00").unwrap();
        assert!(report.contains("+3.0 h"));
    }
}
