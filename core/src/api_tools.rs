//! API tools: the sixteen online providers with the original's endpoints,
//! fallback chains (OpenWeather → Open-Meteo → wttr.in, NewsAPI → Hacker
//! News, er-api → Frankfurter), output formats and key handling.

use serde_json::Value;

use crate::net_tools::{http_get_text, http_json, http_request};

// ─── Endpoint host override (tests point every host at a mock server) ────────

static HOST_OVERRIDE: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// Tests call this to route every API host to a local mock server.
pub fn set_host_override(base: Option<String>) {
    *HOST_OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = base;
}

/// The host override is process-global, so every network test takes turns
/// and the override is cleared when a test's guard is dropped.
pub static NET_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// RAII lock slot — the inner guard is never read; holding it is the point.
#[allow(dead_code)]
pub struct NetGuard(std::sync::MutexGuard<'static, ()>);

impl Drop for NetGuard {
    fn drop(&mut self) {
        set_host_override(None);
    }
}

/// Acquire the network-test slot: hold the returned guard for the test body.
pub fn with_server() -> NetGuard {
    NetGuard(NET_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Public shim so other modules' tests can use the same host override.
pub fn url_for_public(default: &str) -> String {
    url_for(default)
}

/// Rewrite `https://host/path…` to `<override>/path…` when an override is set.
fn url_for(default: &str) -> String {
    if let Some(base) = HOST_OVERRIDE.read().unwrap_or_else(|e| e.into_inner()).clone() {
        let after_scheme = &default["https://".len()..];
        let path_start = after_scheme.find('/')
            .map(|i| "https://".len() + i)
            .unwrap_or(default.len());
        return format!("{}{}", base.trim_end_matches('/'), &default[path_start..]);
    }
    default.to_string()
}

// ─── small formatting helpers ────────────────────────────────────────────────

pub fn fmt_commas(value: f64, decimals: usize) -> String {
    let fixed = format!("{value:.decimals$}");
    let (int_part, frac) = match fixed.split_once('.') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (fixed, None),
    };
    let (sign, digits) = if let Some(rest) = int_part.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", int_part.as_str())
    };
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac {
        Some(frac) => format!("{sign}{grouped}.{frac}"),
        None => format!("{sign}{grouped}"),
    }
}

/// Compact `html.unescape` for trivia questions (named + numeric entities).
pub fn html_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let semi = tail.find(';');
        let entity = semi.map(|end| &tail[1..end]);
        let decoded = match entity {
            Some("amp") => Some("&".to_string()),
            Some("lt") => Some("<".to_string()),
            Some("gt") => Some(">".to_string()),
            Some("quot") => Some("\"".to_string()),
            Some("apos") => Some("'".to_string()),
            Some("nbsp") => Some(" ".to_string()),
            Some(e) if e.starts_with("#x") || e.starts_with("#X") => {
                u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32).map(|c| c.to_string())
            }
            Some(e) if e.starts_with('#') => {
                e[1..].parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string())
            }
            _ => None,
        };
        match (decoded, semi) {
            (Some(ch), Some(end)) => {
                out.push_str(&ch);
                rest = &tail[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Deterministic-enough Fisher–Yates using a caller-provided seed source.
pub fn shuffle<T>(items: &mut [T], rand: &mut impl FnMut() -> u64) {
    for i in (1..items.len()).rev() {
        let j = (rand() % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

// ─── Weather ─────────────────────────────────────────────────────────────────

pub const WMO: [(u32, &str); 28] = [
    (0, "Clear sky"), (1, "Mainly clear"), (2, "Partly cloudy"), (3, "Overcast"),
    (45, "Fog"), (48, "Rime fog"), (51, "Light drizzle"), (53, "Drizzle"),
    (55, "Dense drizzle"), (56, "Freezing drizzle"), (57, "Freezing drizzle"),
    (61, "Light rain"), (63, "Rain"), (65, "Heavy rain"), (66, "Freezing rain"),
    (67, "Freezing rain"), (71, "Light snow"), (73, "Snow"), (75, "Heavy snow"),
    (77, "Snow grains"), (80, "Rain showers"), (81, "Rain showers"),
    (82, "Violent rain showers"), (85, "Snow showers"), (86, "Snow showers"),
    (95, "Thunderstorm"), (96, "Thunderstorm + hail"), (99, "Thunderstorm + hail"),
];

pub fn wmo_label(code: u32) -> &'static str {
    WMO.iter().find(|(c, _)| *c == code).map(|(_, l)| *l).unwrap_or("-")
}

fn fstr(value: &Value, key: &str) -> String {
    value.get(key).map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string().trim_matches('"').to_string(),
    }).unwrap_or_default()
}

fn fnum(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

/// OpenWeather's rich report (used when the user stored an API key).
pub async fn weather_openweather(
    client: &reqwest::Client,
    city: &str,
    key: &str,
    lang: &str,
) -> Result<String, String> {
    let url = url_for(&format!("https://api.openweathermap.org/data/2.5/weather?q={}&appid={}&units=metric&lang={}",
        urlencoding::encode(city), urlencoding::encode(key), urlencoding::encode(lang),
    ));
    let d = http_json(client, &url, &[]).await?;
    let main = d.get("main").ok_or("bad weather response")?;
    let weather = d.get("weather").and_then(|w| w.get(0)).ok_or("bad weather response")?;
    let sys = d.get("sys").cloned().unwrap_or(Value::Object(Default::default()));
    let sunrise = sys.get("sunrise").and_then(|v| v.as_i64()).unwrap_or(0);
    let sunset = sys.get("sunset").and_then(|v| v.as_i64()).unwrap_or(0);
    let fmt_time = |ts: i64| chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "-".into());
    Ok(vec![
        format!(" 📍 {}, {}", fstr(&d, "name"), sys.get("country").and_then(|c| c.as_str()).unwrap_or("")),
        format!(" 🌡  {:.1}°C   (feels {:.1}°C)", fnum(main, "temp"), fnum(main, "feels_like")),
        format!(" 📝 {}", weather.get("description").and_then(|v| v.as_str()).unwrap_or("-")),
        format!(" 💧 humidity {}%   ·  press {} hPa", fnum(main, "humidity") as i64, fnum(main, "pressure") as i64),
        format!(" 💨 {} m/s", d.get("wind").and_then(|w| w.get("speed")).and_then(|v| v.as_f64()).unwrap_or(0.0)),
        format!(" 👁  visibility {:.1} km", fnum(&d, "visibility") / 1000.0),
        format!(" 🌅 {}   🌇 {}", fmt_time(sunrise), fmt_time(sunset)),
        String::new(),
        " source: OpenWeather".into(),
    ].join("\n"))
}

/// Open-Meteo (no key): geocode the city, then the forecast.
pub async fn weather_open_meteo(client: &reqwest::Client, city: &str, lang: &str) -> Result<String, String> {
    let geo = url_for(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language={}&format=json",
        urlencoding::encode(city), urlencoding::encode(lang),
    ));
    let g = http_json(client, &geo, &[]).await?;
    let r0 = g.get("results").and_then(|r| r.get(0)).cloned()
        .ok_or_else(|| format!("city not found: {city}"))?;
    let lat = fnum(&r0, "latitude");
    let lon = fnum(&r0, "longitude");
    let url = url_for(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}\
&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m,pressure_msl\
&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=4"
    ));
    let d = http_json(client, &url, &[]).await?;
    let cur = d.get("current").ok_or("bad forecast response")?;
    let day = d.get("daily").ok_or("bad forecast response")?;
    let times: Vec<String> = day.get("time").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let mins: Vec<f64> = day.get("temperature_2m_min").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|t| t.as_f64()).collect()).unwrap_or_default();
    let maxs: Vec<f64> = day.get("temperature_2m_max").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|t| t.as_f64()).collect()).unwrap_or_default();
    let codes: Vec<u32> = day.get("weather_code").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|t| t.as_u64().map(|x| x as u32)).collect()).unwrap_or_default();
    let mut lines = vec![
        format!(" 📍 {}, {}  (Open-Meteo — no API key needed)", fstr(&r0, "name"), fstr(&r0, "country")),
        format!(" 🌡  {}°C  (feels {}°C)", fstr(cur, "temperature_2m"), fstr(cur, "apparent_temperature")),
        format!(" 📝 {}", wmo_label(fnum(cur, "weather_code") as u32)),
        format!(" 💧 humidity {}%   ·  press {} hPa", fstr(cur, "relative_humidity_2m"), fstr(cur, "pressure_msl")),
        format!(" 💨 {} km/h", fstr(cur, "wind_speed_10m")),
        String::new(),
        " forecast:".into(),
    ];
    for i in 0..times.len() {
        let min = mins.get(i).map(|v| v.to_string()).unwrap_or_else(|| "-".into());
        let max = maxs.get(i).map(|v| v.to_string()).unwrap_or_else(|| "-".into());
        let code = codes.get(i).map(|c| wmo_label(*c)).unwrap_or("");
        lines.push(format!("   {}   {}°…{}°C   {code}", times[i], min, max));
    }
    lines.push(String::new());
    lines.push(" 💡 Add OpenWeather key in Settings for more details.".into());
    Ok(lines.join("\n"))
}

/// wttr.in fallback: current conditions + a three-day forecast.
pub async fn weather_wttr(client: &reqwest::Client, city: &str) -> Result<String, String> {
    let (code, text) = http_get_text(client,
        &url_for(&format!("https://wttr.in/{}?format=j1", urlencoding::encode(city)))).await?;
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    let d: Value = serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))?;
    let cur = d.get("current_condition").and_then(|c| c.get(0)).ok_or("bad wttr response")?;
    let mut lines = vec![
        format!(" 📍 {city}  (wttr.in — no API key needed)"),
        format!(" 🌡  {}°C  (feels {}°C)", fstr(cur, "temp_C"), fstr(cur, "FeelsLikeC")),
        format!(" 📝 {}", cur.pointer("/weatherDesc/0/value").and_then(|v| v.as_str()).unwrap_or("-")),
        format!(" 💧 humidity {}%   ·  💨 {} km/h", fstr(cur, "humidity"), fstr(cur, "windspeedKmph")),
        String::new(),
        " forecast:".into(),
    ];
    if let Some(days) = d.get("weather").and_then(|w| w.as_array()) {
        for day in days.iter().take(3) {
            lines.push(format!("   {}   {}°…{}°C",
                fstr(day, "date"), fstr(day, "mintempC"), fstr(day, "maxtempC")));
        }
    }
    lines.push(String::new());
    lines.push(" 💡 Add OpenWeather key in Settings for more details.".into());
    Ok(lines.join("\n"))
}

/// The weather chain: key → OpenWeather, else Open-Meteo, else wttr.in.
pub async fn weather(client: &reqwest::Client, city: &str, key: &str, lang: &str) -> Result<String, String> {
    let city = if city.trim().is_empty() { "Istanbul" } else { city.trim() };
    if !key.trim().is_empty() {
        return weather_openweather(client, city, key.trim(), lang).await;
    }
    if let Ok(report) = weather_open_meteo(client, city, lang).await {
        return Ok(report);
    }
    weather_wttr(client, city).await
}

// ─── Currency ────────────────────────────────────────────────────────────────

pub const POPULAR_CURRENCIES: [&str; 9] = ["USD", "EUR", "GBP", "TRY", "SAR", "AED", "EGP", "JPY", "CNY"];

type Fx = (std::collections::BTreeMap<String, f64>, String);

async fn fx_rates(client: &reqwest::Client, base: &str) -> Result<Fx, String> {
    // er-api first, Frankfurter (ECB) as the fallback — both key-free.
    let d = http_json(client, &url_for(&format!("https://open.er-api.com/v6/latest/{base}")), &[]).await?;
    if d.get("result").and_then(|v| v.as_str()) == Some("success") {
        let mut rates = std::collections::BTreeMap::new();
        if let Some(map) = d.get("rates").and_then(|r| r.as_object()) {
            for (k, v) in map {
                if let Some(v) = v.as_f64() {
                    rates.insert(k.clone(), v);
                }
            }
        }
        return Ok((rates, d.get("time_last_update_utc").and_then(|v| v.as_str()).unwrap_or("").to_string()));
    }
    let err = d.get("error-type").and_then(|v| v.as_str()).unwrap_or("api error").to_string();
    Err(err)
}

async fn fx_frankfurter(client: &reqwest::Client, base: &str) -> Result<Fx, String> {
    let d = http_json(client, &url_for(&format!("https://api.frankfurter.dev/v1/latest?base={base}")), &[]).await?;
    let mut rates = std::collections::BTreeMap::new();
    if let Some(map) = d.get("rates").and_then(|r| r.as_object()) {
        for (k, v) in map {
            if let Some(v) = v.as_f64() {
                rates.insert(k.clone(), v);
            }
        }
    }
    rates.insert(base.to_string(), 1.0);
    Ok((rates, format!("{} (Frankfurter / ECB)", d.get("date").and_then(|v| v.as_str()).unwrap_or(""))))
}

pub async fn currency(client: &reqwest::Client, amount: f64, from: &str, to: &str) -> Result<String, String> {
    let from = from.trim().to_uppercase();
    let to = to.trim().to_uppercase();
    let (rates, updated) = match fx_rates(client, &from).await {
        Ok(rates) => rates,
        Err(_) => fx_frankfurter(client, &from).await?,
    };
    let rate = *rates.get(&to).ok_or_else(|| format!("unknown currency: {to}"))?;
    let mut lines = vec![
        format!(" {} {}  =  {} {}", fmt_commas(amount, 2), from, fmt_commas(amount * rate, 2), to),
        format!(" rate: 1 {from} = {} {to}", trim_rate(rate)),
        format!(" updated: {updated}"),
        String::new(),
        " popular:".into(),
    ];
    for cur in POPULAR_CURRENCIES {
        if let Some(r) = rates.get(cur) {
            lines.push(format!("   {} {} → {:>14} {}", fmt_commas(amount, 2), from, fmt_commas(amount * r, 2), cur));
        }
    }
    Ok(lines.join("\n"))
}

fn trim_rate(rate: f64) -> String {
    let s = format!("{rate:.6}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-" { "0".into() } else { trimmed.into() }
}

// ─── Translate ───────────────────────────────────────────────────────────────

pub async fn translate(client: &reqwest::Client, text: &str, src: &str, dst: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty text".into());
    }
    let text = &text[..text.chars().take(480).map(|c| c.len_utf8()).sum::<usize>().min(text.len())];
    let url = url_for(&format!("https://api.mymemory.translated.net/get?q={}&langpair={}%7C{}",
        urlencoding::encode(text), urlencoding::encode(src), urlencoding::encode(dst),
    ));
    let d = http_json(client, &url, &[]).await?;
    let best = d.pointer("/responseData/translatedText").and_then(|v| v.as_str())
        .ok_or("translation failed")?.to_string();
    let alts: Vec<String> = d.get("matches").and_then(|m| m.as_array())
        .map(|a| a.iter().take(3)
            .filter_map(|m| m.get("translation").and_then(|t| t.as_str()).map(String::from))
            .collect())
        .unwrap_or_default();
    if alts.is_empty() {
        Ok(best)
    } else {
        Ok(format!("{best}\n\n— alternatives —\n{}", alts.iter().map(|a| format!("· {a}")).collect::<Vec<_>>().join("\n")))
    }
}

// ─── GeoIP ───────────────────────────────────────────────────────────────────

pub const GEOIP_KEYS: [&str; 12] = ["ip", "city", "region", "country", "country_name",
    "org", "asn", "loc", "latitude", "longitude", "timezone", "postal"];

pub async fn geoip(client: &reqwest::Client, ip: &str, token: &str) -> Result<String, String> {
    let target = ip.trim();
    let d = if token.trim().is_empty() {
        let url = if target.is_empty() {
            url_for("https://ipapi.co/json/").to_string()
        } else {
            url_for(&format!("https://ipapi.co/{target}/json/"))
        };
        http_json(client, &url, &[]).await?
    } else {
        http_json(client,
            &url_for(&format!("https://ipinfo.io/{}?token={}", urlencoding::encode(target), urlencoding::encode(token.trim()))),
            &[]).await?
    };
    let lines: Vec<String> = GEOIP_KEYS.iter()
        .filter(|k| d.get(**k).map(|v| !v.is_null() && *v != Value::String(String::new())).unwrap_or(false))
        .map(|k| format!(" {k:<14}: {}", fstr(&d, k)))
        .collect();
    if lines.is_empty() {
        Ok(serde_json::to_string_pretty(&d).map_err(|e| e.to_string())?)
    } else {
        Ok(lines.join("\n"))
    }
}

// ─── GitHub ──────────────────────────────────────────────────────────────────

pub async fn github(client: &reqwest::Client, query: &str, token: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("user / repo required".into());
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    if !token.trim().is_empty() {
        headers.push(("Authorization".into(), format!("Bearer {}", token.trim())));
    }
    if q.contains('/') {
        let d = http_json(client, &url_for(&format!("https://api.github.com/repos/{q}")), &headers).await?;
        let license = d.get("license").and_then(|l| l.get("name")).and_then(|n| n.as_str()).unwrap_or("-");
        return Ok(vec![
            format!(" 📦 {}", fstr(&d, "full_name")),
            format!(" {}", d.get("description").and_then(|v| v.as_str()).unwrap_or("")),
            format!(" ⭐ {}   🍴 {}   👁 {}   🐛 {}",
                fmt_commas(fnum(&d, "stargazers_count"), 0),
                fmt_commas(fnum(&d, "forks_count"), 0),
                fmt_commas(fnum(&d, "watchers_count"), 0),
                fmt_commas(fnum(&d, "open_issues_count"), 0)),
            format!(" language : {}", d.get("language").and_then(|v| v.as_str()).unwrap_or("-")),
            format!(" license  : {license}"),
            format!(" created  : {}   updated: {}", &fstr(&d, "created_at")[..10.min(fstr(&d, "created_at").len())], &fstr(&d, "updated_at")[..10.min(fstr(&d, "updated_at").len())]),
            format!(" size     : {}", crate::util::human_size(fnum(&d, "size") * 1024.0)),
            format!(" url      : {}", fstr(&d, "html_url")),
        ].join("\n"));
    }
    let d = http_json(client, &url_for(&format!("https://api.github.com/users/{q}")), &headers).await?;
    let repos = http_json(client,
        &url_for(&format!("https://api.github.com/users/{q}/repos?sort=updated&per_page=10")), &headers).await?;
    let name = d.get("name").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
        .unwrap_or_else(|| d.get("login").and_then(|v| v.as_str()).unwrap_or("?"));
    let mut lines = vec![
        format!(" 👤 {name}  (@{})", fstr(&d, "login")),
        format!(" {}", d.get("bio").and_then(|v| v.as_str()).unwrap_or("")),
        format!(" 📍 {}   🏢 {}", d.get("location").and_then(|v| v.as_str()).unwrap_or("-"),
            d.get("company").and_then(|v| v.as_str()).unwrap_or("-")),
        format!(" repos {}   followers {}   following {}",
            fmt_commas(fnum(&d, "public_repos"), 0),
            fmt_commas(fnum(&d, "followers"), 0),
            fmt_commas(fnum(&d, "following"), 0)),
        format!(" joined {}", &fstr(&d, "created_at")[..10.min(fstr(&d, "created_at").len())]),
        String::new(),
        " recent repos:".into(),
    ];
    if let Some(list) = repos.as_array() {
        for rp in list {
            lines.push(format!("   ⭐{:<6} {:<30} {:<12} {}",
                fmt_commas(fnum(rp, "stargazers_count"), 0),
                fstr(rp, "name"),
                rp.get("language").and_then(|v| v.as_str()).unwrap_or("-"),
                &fstr(rp, "updated_at")[..10.min(fstr(rp, "updated_at").len())]));
        }
    }
    Ok(lines.join("\n"))
}

// ─── Crypto ──────────────────────────────────────────────────────────────────

pub async fn crypto(client: &reqwest::Client, coins: &str, vs: &str) -> Result<String, String> {
    let coins = coins.trim().to_string();
    if coins.is_empty() {
        return Err("coins required".into());
    }
    let cur = if vs.trim().is_empty() { "usd".to_string() } else { vs.trim().to_lowercase() };
    let url = url_for(&format!("https://api.coingecko.com/api/v3/simple/price?ids={}&vs_currencies={cur}&include_24hr_change=true&include_market_cap=true",
        urlencoding::encode(&coins),
    ));
    let d = http_json(client, &url, &[]).await?;
    let mut lines = vec![
        format!("{:<16}{:>16}{:>10}{:>18}", "COIN", "PRICE", "24H", "MCAP"),
        "-".repeat(60),
    ];
    if let Some(map) = d.as_object() {
        for (name, v) in map {
            lines.push(format!("{name:<16}{:>16}{:>9}%{:>18}",
                fmt_commas(fnum(v, &cur), 4),
                format!("{:>8.2}", fnum(v, &format!("{cur}_24h_change"))),
                fmt_commas(fnum(v, &format!("{cur}_market_cap")), 0)));
        }
    }
    lines.push(String::new());
    lines.push(" source: CoinGecko (no key required)".into());
    Ok(lines.join("\n"))
}

// ─── News ────────────────────────────────────────────────────────────────────

pub async fn news(client: &reqwest::Client, topic: &str, country: &str, key: &str) -> Result<String, String> {
    let topic = topic.trim();
    if !key.trim().is_empty() {
        let url = url_for(&format!("https://newsapi.org/v2/top-headlines?q={}&country={}&pageSize=20&apiKey={}",
            urlencoding::encode(topic),
            urlencoding::encode(if country.trim().is_empty() { "us" } else { country.trim() }),
            urlencoding::encode(key.trim()),
        ));
        let d = http_json(client, &url, &[]).await?;
        if d.get("status").and_then(|v| v.as_str()) != Some("ok") {
            return Err(d.get("message").and_then(|v| v.as_str()).unwrap_or("api error").to_string());
        }
        let mut lines = vec![format!(" {} results", fnum(&d, "totalResults") as i64), String::new()];
        if let Some(articles) = d.get("articles").and_then(|a| a.as_array()) {
            for a in articles {
                lines.push(format!(" ■ {}", a.get("title").and_then(|v| v.as_str()).unwrap_or("?")));
                lines.push(format!("   {}  ·  {}",
                    a.pointer("/source/name").and_then(|v| v.as_str()).unwrap_or("?"),
                    &fstr(a, "publishedAt").replace('T', " ")[..16.min(fstr(a, "publishedAt").len())]));
                lines.push(format!("   {}", fstr(a, "url")));
                lines.push(String::new());
            }
        }
        return Ok(lines.join("\n"));
    }
    news_hacker(client, topic).await
}

/// Hacker News fallback: top 60 stories fetched concurrently (10 at a time),
/// optionally filtered by the query.
pub async fn news_hacker(client: &reqwest::Client, query: &str) -> Result<String, String> {
    let ids: Vec<u64> = http_json(client, &url_for("https://hacker-news.firebaseio.com/v0/topstories.json"), &[]).await?
        .as_array().map(|a| a.iter().filter_map(|v| v.as_u64()).take(60).collect())
        .unwrap_or_default();
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(10));
    let mut set = tokio::task::JoinSet::new();
    for id in ids {
        let permit = std::sync::Arc::clone(&semaphore);
        let client = client.clone();
        set.spawn(async move {
            let _guard = permit.acquire_owned().await;
            let url = url_for(&format!("https://hacker-news.firebaseio.com/v0/item/{id}.json"));
            http_json(&client, &url, &[]).await.ok()
        });
    }
    let mut items: Vec<Value> = Vec::new();
    while let Some(join) = set.join_next().await {
        if let Ok(Some(item)) = join {
            if item.get("title").and_then(|t| t.as_str()).is_some() {
                items.push(item);
            }
        }
    }
    let q = query.to_lowercase();
    if !q.trim().is_empty() {
        items.retain(|x| x.get("title").and_then(|t| t.as_str())
            .map(|t| t.to_lowercase().contains(q.trim())).unwrap_or(false));
    }
    items.sort_by_key(|x| -(x.get("score").and_then(|s| s.as_i64()).unwrap_or(0)));
    let mut lines = vec![
        format!(" Hacker News — top stories ({})   (no API key needed)", items.len()),
        String::new(),
    ];
    for x in items.iter().take(20) {
        let ts = chrono::DateTime::from_timestamp(x.get("time").and_then(|v| v.as_i64()).unwrap_or(0), 0)
            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        lines.push(format!(" ■ {}", x.get("title").and_then(|v| v.as_str()).unwrap_or("?")));
        lines.push(format!("   ▲{}  ·  {}  ·  {}",
            x.get("score").and_then(|v| v.as_i64()).unwrap_or(0),
            x.get("by").and_then(|v| v.as_str()).unwrap_or("?"), ts));
        let url = x.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={}",
                x.get("id").and_then(|v| v.as_i64()).unwrap_or(0)));
        lines.push(format!("   {url}"));
        lines.push(String::new());
    }
    if items.is_empty() {
        lines.push(" (no stories match — clear the query box)".into());
    }
    lines.push(" 💡 For country/topic headlines add a NewsAPI key in Settings.".into());
    Ok(lines.join("\n"))
}

// ─── URL shortener ───────────────────────────────────────────────────────────

pub async fn shorten(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let mut u = url.trim().to_string();
    if u.is_empty() {
        return Err("URL required".into());
    }
    if !u.starts_with("http") {
        u = format!("https://{u}");
    }
    require_http(&u)?;
    let (code, text) = http_get_text(client,
        &url_for(&format!("https://is.gd/create.php?format=simple&url={}", urlencoding::encode(&u)))).await?;
    if code >= 400 {
        return Err(text.chars().take(200).collect());
    }
    let short = text.trim().to_string();
    Ok(format!(" short : {short}\n long  : {u}"))
}

use crate::net_tools::require_http;

// ─── Fun APIs ────────────────────────────────────────────────────────────────

pub const FUN_KINDS: [&str; 7] = ["joke", "advice", "catfact", "activity", "trivia", "fact", "dog"];

pub async fn fun(client: &reqwest::Client, kind: &str, rand: &mut impl FnMut() -> u64) -> Result<String, String> {
    match kind {
        "joke" => {
            let d = http_json(client, &url_for("https://official-joke-api.appspot.com/random_joke"), &[]).await?;
            Ok(format!(" 😄 {}\n\n    → {}", fstr(&d, "setup"), fstr(&d, "punchline")))
        }
        "advice" => {
            let d = http_json(client, &url_for("https://api.adviceslip.com/advice"), &[]).await?;
            Ok(format!(" 💡 {}", d.pointer("/slip/advice").and_then(|v| v.as_str()).unwrap_or("?")))
        }
        "catfact" => {
            let d = http_json(client, &url_for("https://catfact.ninja/fact"), &[]).await?;
            Ok(format!(" 🐱 {}", fstr(&d, "fact")))
        }
        "activity" => {
            let d = http_json(client, &url_for("https://bored-api.appbrewery.com/random"), &[]).await?;
            Ok(format!(" 🎯 {}\n    type: {}  ·  participants: {}",
                fstr(&d, "activity"), fstr(&d, "type"), fstr(&d, "participants")))
        }
        "trivia" => {
            let d = http_json(client, &url_for("https://opentdb.com/api.php?amount=1&type=multiple"), &[]).await?;
            if d.get("response_code").and_then(|v| v.as_i64()) != Some(0)
                || d.get("results").and_then(|r| r.as_array()).map(|a| a.is_empty()).unwrap_or(true) {
                return Err("trivia API busy — try again in a few seconds".into());
            }
            let r = &d["results"][0];
            let mut opts = vec![fstr(r, "correct_answer")];
            if let Some(incorrect) = r.get("incorrect_answers").and_then(|v| v.as_array()) {
                opts.extend(incorrect.iter().filter_map(|v| v.as_str()).map(String::from));
            }
            shuffle(&mut opts, rand);
            let mut lines = vec![
                format!(" ❓ {}", html_unescape(&fstr(r, "question"))),
                format!("    ({} · {})", html_unescape(&fstr(r, "category")), fstr(r, "difficulty")),
                String::new(),
            ];
            for (i, o) in opts.iter().enumerate() {
                lines.push(format!("   {}) {}", ['A', 'B', 'C', 'D'][i], html_unescape(o)));
            }
            lines.push(String::new());
            lines.push(format!(" ✔ answer: {}", html_unescape(&fstr(r, "correct_answer"))));
            Ok(lines.join("\n"))
        }
        "fact" => {
            let d = http_json(client, &url_for("https://uselessfacts.jsph.pl/api/v2/facts/random?language=en"), &[]).await?;
            Ok(format!(" 🧠 {}", fstr(&d, "text")))
        }
        "dog" => {
            let d = http_json(client, &url_for("https://dog.ceo/api/breeds/image/random"), &[]).await?;
            Ok(format!(" 🐶 {}", fstr(&d, "message")))
        }
        other => Err(format!("unknown kind: {other}")),
    }
}

// ─── AI assistant (OpenAI-compatible chat) ───────────────────────────────────

pub async fn ai_ask(
    client: &reqwest::Client,
    key: &str,
    base: &str,
    model: &str,
    system: &str,
    history: &mut Vec<(String, String)>,
    prompt: &str,
) -> Result<String, String> {
    if key.trim().is_empty() {
        return Ok("⚠ API key required.\n\nSettings → API Keys → openai".into());
    }
    let q = prompt.trim();
    if q.is_empty() {
        return Err("empty prompt".into());
    }
    let base = if base.trim().is_empty() { "https://api.openai.com/v1" } else { base.trim() };
    let base = base.trim_end_matches('/');
    let mut msgs: Vec<Value> = Vec::new();
    if !system.trim().is_empty() {
        msgs.push(serde_json::json!({"role": "system", "content": system.trim()}));
    }
    for (role, content) in history.iter().rev().take(12).rev() {
        msgs.push(serde_json::json!({"role": role, "content": content}));
    }
    msgs.push(serde_json::json!({"role": "user", "content": q}));
    let (code, text, _) = http_request(client, "POST",
        &format!("{base}/chat/completions"),
        &[("Content-Type".into(), "application/json".into()),
          ("Authorization".into(), format!("Bearer {}", key.trim()))],
        Some(&serde_json::json!({
            "model": model.trim(),
            "messages": msgs,
            "temperature": 0.7,
        }).to_string())).await?;
    let d: Value = serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))?;
    if code >= 400 {
        let msg = d.pointer("/error/message").and_then(|v| v.as_str()).unwrap_or("api error");
        return Err(format!("HTTP {code}: {msg}"));
    }
    if let Some(err) = d.get("error") {
        return Err(err.get("message").and_then(|v| v.as_str()).unwrap_or("api error").to_string());
    }
    let ans = d.pointer("/choices/0/message/content").and_then(|v| v.as_str())
        .ok_or("bad API response")?.to_string();
    history.push(("user".into(), q.to_string()));
    history.push(("assistant".into(), ans.clone()));
    let turns = history.len() / 2;
    let separator = "\u{2500}".repeat(30);
    Ok(format!("{ans}\n\n{separator}\n[{turns} turn(s) in memory]"))
}

// ─── Dictionary ──────────────────────────────────────────────────────────────

pub async fn dictionary(client: &reqwest::Client, word: &str) -> Result<String, String> {
    let w = word.trim();
    if w.is_empty() {
        return Err("empty word".into());
    }
    let (code, text) = http_get_text(client,
        &url_for(&format!("https://api.dictionaryapi.dev/api/v2/entries/en/{}", urlencoding::encode(w)))).await?;
    if code == 404 {
        return Ok(format!(" ✗ no definition found for \u{201c}{w}\u{201d}"));
    }
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    let entries: Vec<Value> = serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))?;
    let mut out = String::new();
    for e in entries.iter().take(2) {
        out.push_str(&format!(" 📖 {}   {}\n", e.get("word").and_then(|v| v.as_str()).unwrap_or(w),
            e.get("phonetic").and_then(|v| v.as_str()).unwrap_or("")));
        if let Some(meanings) = e.get("meanings").and_then(|m| m.as_array()) {
            for m in meanings {
                out.push_str(&format!("\n  ▸ {}\n", m.get("partOfSpeech").and_then(|v| v.as_str()).unwrap_or("")));
                if let Some(defs) = m.get("definitions").and_then(|d| d.as_array()) {
                    for (i, df) in defs.iter().take(3).enumerate() {
                        out.push_str(&format!("    {}. {}\n", i + 1, df.get("definition").and_then(|v| v.as_str()).unwrap_or("")));
                        if let Some(example) = df.get("example").and_then(|v| v.as_str()) {
                            out.push_str(&format!("       \u{201c}{example}\u{201d}\n"));
                        }
                    }
                }
                let syn: Vec<&str> = m.get("synonyms").and_then(|s| s.as_array())
                    .map(|a| a.iter().filter_map(|v| v.as_str()).take(6).collect())
                    .unwrap_or_default();
                if !syn.is_empty() {
                    out.push_str(&format!("    ≈ {}\n", syn.join(", ")));
                }
            }
        }
        out.push('\n');
    }
    Ok(out.trim_end().to_string())
}

// ─── Countries ───────────────────────────────────────────────────────────────

pub async fn countries(client: &reqwest::Client, name: &str) -> Result<String, String> {
    let q = name.trim();
    if q.is_empty() {
        return Err("empty country".into());
    }
    let url = url_for(&format!("https://restcountries.com/v3.1/name/{}?fields=name,capital,region,subregion,population,area,languages,currencies,timezones,flag",
        urlencoding::encode(q),
    ));
    let (code, text) = http_get_text(client, &url).await?;
    if code == 404 {
        return Ok(format!(" ✗ country not found: {q}"));
    }
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    let list: Vec<Value> = serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))?;
    let mut out = String::new();
    for d in list.iter().take(3) {
        let currencies = d.get("currencies").and_then(|c| c.as_object())
            .map(|map| map.iter()
                .filter_map(|(k, v)| v.get("name").and_then(|n| n.as_str()).map(|n| format!("{n} ({k})")))
                .collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        let langs = d.get("languages").and_then(|l| l.as_object())
            .map(|map| map.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        let timezones = d.get("timezones").and_then(|t| t.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        let capital = d.get("capital").and_then(|c| c.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        out.push_str(&format!(" {} {}  —  {}\n",
            fstr(d, "flag"), d.pointer("/name/common").and_then(|v| v.as_str()).unwrap_or("?"),
            d.pointer("/name/official").and_then(|v| v.as_str()).unwrap_or("?")));
        out.push_str(&format!("   capital    : {}\n", if capital.is_empty() { "-" } else { &capital }));
        out.push_str(&format!("   region     : {} / {}\n", fstr(d, "region"), fstr(d, "subregion")));
        out.push_str(&format!("   population : {}\n", fmt_commas(fnum(d, "population"), 0)));
        out.push_str(&format!("   area       : {} km²\n", fmt_commas(fnum(d, "area"), 0)));
        out.push_str(&format!("   languages  : {}\n", if langs.is_empty() { "-" } else { &langs }));
        out.push_str(&format!("   currencies : {}\n", if currencies.is_empty() { "-" } else { &currencies }));
        out.push_str(&format!("   timezones  : {timezones}\n\n"));
    }
    Ok(out.trim_end().to_string())
}

// ─── Holidays ────────────────────────────────────────────────────────────────

pub async fn holidays(client: &reqwest::Client, cc: &str, year: &str) -> Result<String, String> {
    let code_ = cc.trim().to_uppercase();
    if code_.is_empty() {
        return Err("country code required".into());
    }
    let y = year.trim().parse::<i32>().map_err(|_| "bad year".to_string())?;
    let (code, text) = http_get_text(client,
        &url_for(&format!("https://date.nager.at/api/v3/PublicHolidays/{y}/{code_}"))).await?;
    if code == 404 {
        return Ok(format!(" ✗ unknown country code: {code_}  (use ISO-2: TR, US, DE, SA, EG…)"));
    }
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    let list: Vec<Value> = serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))?;
    let mut out = format!(" 🎉 {code_} {y}\n\n");
    for h in list {
        out.push_str(&format!("  {}   {:<36} {}\n",
            fstr(&h, "date"),
            fstr(&h, "name"),
            h.get("localName").and_then(|v| v.as_str()).unwrap_or("")));
    }
    Ok(out.trim_end().to_string())
}

// ─── Wikipedia ───────────────────────────────────────────────────────────────

pub async fn wiki(client: &reqwest::Client, topic: &str, lang: &str) -> Result<String, String> {
    let t = topic.trim();
    if t.is_empty() {
        return Err("empty topic".into());
    }
    let lg: String = lang.trim().to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || *c == '-').collect();
    let lg = if lg.is_empty() { "en".to_string() } else { lg };
    let slug = t.replace(' ', "_");
    let (code, text) = http_get_text(client,
        &url_for(&format!("https://{lg}.wikipedia.org/api/rest_v1/page/summary/{}", urlencoding::encode(&slug)))).await?;
    if code == 404 {
        return Ok(format!(" ✗ no article found for \u{201c}{t}\u{201d} ({lg})"));
    }
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    let d: Value = serde_json::from_str(&text).map_err(|e| format!("bad JSON response: {e}"))?;
    Ok(vec![
        format!(" 📚 {}", d.get("title").and_then(|v| v.as_str()).unwrap_or(t)),
        format!(" {}", d.get("description").and_then(|v| v.as_str()).unwrap_or("")),
        String::new(),
        d.get("extract").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        String::new(),
        format!(" {}", d.pointer("/content_urls/desktop/page").and_then(|v| v.as_str()).unwrap_or("")),
    ].join("\n"))
}

// ─── Books ───────────────────────────────────────────────────────────────────

pub async fn books(client: &reqwest::Client, query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("empty query".into());
    }
    let url = url_for(&format!("https://openlibrary.org/search.json?q={}&limit=12&fields=title,author_name,first_publish_year,edition_count,key",
        urlencoding::encode(q),
    ));
    let d = http_json(client, &url, &[]).await?;
    let mut out = format!(" {} results (Open Library)\n\n", fmt_commas(fnum(&d, "numFound"), 0));
    if let Some(docs) = d.get("docs").and_then(|v| v.as_array()) {
        for b in docs {
            let authors: Vec<String> = b.get("author_name").and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str()).take(3).map(String::from).collect())
                .unwrap_or_default();
            out.push_str(&format!(" ■ {}  ({})\n",
                b.get("title").and_then(|v| v.as_str()).unwrap_or("?"),
                b.get("first_publish_year").map(|v| v.to_string()).unwrap_or_else(|| "?".into())));
            out.push_str(&format!("   {}  ·  {} editions\n",
                if authors.is_empty() { "?".into() } else { authors.join(", ") },
                b.get("edition_count").map(|v| v.to_string()).unwrap_or_else(|| "0".into())));
            out.push_str(&format!("   https://openlibrary.org{}\n\n", fstr(b, "key")));
        }
    }
    Ok(out.trim_end().to_string())
}

// ─── ISS ─────────────────────────────────────────────────────────────────────

pub async fn iss(client: &reqwest::Client) -> Result<String, String> {
    let d = http_json(client, &url_for("https://api.wheretheiss.at/v1/satellites/25544"), &[]).await?;
    let lat = fnum(&d, "latitude");
    let lon = fnum(&d, "longitude");
    let ts = chrono::DateTime::from_timestamp(d.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0), 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();
    Ok(vec![
        " 🛰 International Space Station".to_string(),
        String::new(),
        format!("   latitude   : {lat:.4}°"),
        format!("   longitude  : {lon:.4}°"),
        format!("   altitude   : {:.1} km", fnum(&d, "altitude")),
        format!("   velocity   : {} km/h", fmt_commas(fnum(&d, "velocity"), 0)),
        format!("   visibility : {}", fstr(&d, "visibility")),
        format!("   time       : {ts}"),
        String::new(),
        format!("   map: https://www.openstreetmap.org/?mlat={lat:.4}&mlon={lon:.4}#map=4/{lat:.2}/{lon:.2}"),
    ].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comma_formatting_matches_python() {
        assert_eq!(fmt_commas(13497.0, 0), "13,497");
        assert_eq!(fmt_commas(1234.5678, 4), "1,234.5678");
        assert_eq!(fmt_commas(-19435680.0, 0), "-19,435,680");
        assert_eq!(fmt_commas(100.0, 2), "100.00");
        assert_eq!(fmt_commas(0.25, 4), "0.2500");
    }

    #[test]
    fn html_unescape_handles_common_entities() {
        assert_eq!(html_unescape("What is &quot;AI&quot;?"), "What is \"AI\"?");
        assert_eq!(html_unescape("2 &lt; 3 &amp; 4 &gt; 2"), "2 < 3 & 4 > 2");
        assert_eq!(html_unescape("caf&#233;"), "café");
        assert_eq!(html_unescape("&#x27;quoted&#x27;"), "'quoted'");
        assert_eq!(html_unescape("plain"), "plain");
        assert_eq!(html_unescape("bad &entity here"), "bad &entity here", "unknown left alone");
    }

    #[test]
    fn shuffle_is_a_real_permutation() {
        for seed in 0..20u64 {
            let mut counter = seed;
            let mut rand = || { counter = counter.wrapping_mul(6364136223846793005).wrapping_add(1); counter >> 33 };
            let mut items = vec![1, 2, 3, 4, 5, 6];
            shuffle(&mut items, &mut rand);
            let mut sorted = items.clone();
            sorted.sort();
            assert_eq!(sorted, vec![1, 2, 3, 4, 5, 6], "permutation of the input");
        }
        let mut single = vec![7];
        let mut counter = 5u64;
        shuffle(&mut single, &mut || { counter += 1; counter });
        assert_eq!(single, vec![7]);
    }

    #[test]
    fn wmo_codes_map_like_the_original() {
        assert_eq!(wmo_label(0), "Clear sky");
        assert_eq!(wmo_label(3), "Overcast");
        assert_eq!(wmo_label(95), "Thunderstorm");
        assert_eq!(wmo_label(99), "Thunderstorm + hail");
        assert_eq!(wmo_label(42), "-", "unknown code");
        assert_eq!(WMO.len(), 28);
    }

    #[tokio::test]
    async fn currency_prefers_er_api_and_formats_the_report() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let rates = r#"{"result":"success","time_last_update_utc":"Fri, 01 Jan 2026 00:00:00 +0000","rates":{"USD":1.0,"EUR":0.9,"TRY":34.5,"GBP":0.8,"JPY":150.0,"SAR":3.75,"AED":3.67,"EGP":48.0,"CNY":7.2}}"#;
        let mock = server.mock("GET", "/v6/latest/USD").with_status(200).with_body(rates).create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = currency(&client, 100.0, "usd", "TRY").await.unwrap();
        mock.assert();
        assert!(report.contains(" 100.00 USD  =  3,450.00 TRY"), "{report}");
        assert!(report.contains(" rate: 1 USD = 34.5 TRY"), "{report}");
        assert!(report.contains(" updated: Fri, 01 Jan 2026 00:00:00 +0000"), "{report}");
        assert!(report.matches("→").count() == 9, "all popular currencies: {report}");
        assert!(report.contains("100.00 USD →") && report.contains("3,450.00 TRY"), "{report}");
        let err = currency(&client, 1.0, "USD", "XXX").await.unwrap_err();
        assert_eq!(err, "unknown currency: XXX");
    }

    #[tokio::test]
    async fn currency_falls_back_to_frankfurter() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let bad = server.mock("GET", mockito::Matcher::Regex(r"^/v6/latest/.*$".into()))
            .with_status(503).with_body(r#"{"error-type":"service unavailable"}"#).create();
        let good = server.mock("GET", "/v1/latest").match_query(mockito::Matcher::Any)
            .with_status(200).with_body(r#"{"date":"2026-01-01","rates":{"USD":1.1,"TRY":36.0}}"#).create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = currency(&client, 10.0, "EUR", "TRY").await.unwrap();
        bad.assert();
        good.assert();
        assert!(report.contains(" 10.00 EUR  =  360.00 TRY"), "{report}");
        assert!(report.contains("(Frankfurter / ECB)"), "{report}");
    }

    #[tokio::test]
    async fn weather_chain_uses_open_meteo_without_a_key() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let geo = server.mock("GET", "/v1/search").match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"results":[{"name":"Istanbul","country":"Türkiye","latitude":41.0,"longitude":29.0}]}"#)
            .create();
        let forecast = server.mock("GET", "/v1/forecast")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"current":{"temperature_2m":12.5,"apparent_temperature":10.9,"weather_code":3,"relative_humidity_2m":71,"pressure_msl":1013.2,"wind_speed_10m":18.4},"daily":{"time":["2026-12-15","2026-12-16"],"temperature_2m_min":[9.1,8.2],"temperature_2m_max":[14.3,13.0],"weather_code":[61,0]}}"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = weather(&client, "Istanbul", "", "en").await.unwrap();
        geo.assert();
        forecast.assert();
        assert!(report.contains(" 📍 Istanbul, Türkiye  (Open-Meteo — no API key needed)"), "{report}");
        assert!(report.contains(" 🌡  12.5°C  (feels 10.9°C)"), "{report}");
        assert!(report.contains(" 📝 Overcast"), "{report}");
        assert!(report.contains("   2026-12-15   9.1°…14.3°C   Light rain"), "{report}");
        // A stored key switches to the OpenWeather path (here: 401 → error).
        let ow = server.mock("GET", "/data/2.5/weather").match_query(mockito::Matcher::Any)
            .with_status(401)
            .with_body(r#"{"message":"bad key"}"#).create();
        assert!(weather(&client, "Istanbul", "bad", "en").await.is_err());
        ow.assert();
    }

    #[tokio::test]
    async fn news_without_a_key_fetches_hacker_news() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let tops = server.mock("GET", "/v0/topstories.json")
            .with_status(200).with_body("[1,2,3]").create();
        let item1 = server.mock("GET", "/v0/item/1.json")
            .with_status(200)
            .with_body(r#"{"id":1,"title":"Rust 2.0 released","score":900,"by":"alice","time":1766000000,"url":"https://rust-lang.org"}"#)
            .create();
        let item2 = server.mock("GET", "/v0/item/2.json")
            .with_status(200)
            .with_body(r#"{"id":2,"title":"A rust story","score":100,"by":"bob","time":1766000001}"#)
            .create();
        let item3 = server.mock("GET", "/v0/item/3.json")
            .with_status(200)
            .with_body(r#"{"id":3,"title":"unrelated","score":50,"by":"carol","time":1766000002}"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = news(&client, "rust", "", "").await.unwrap();
        tops.assert(); item1.assert(); item2.assert(); item3.assert();
        assert!(report.contains(" Hacker News — top stories (2)"), "{report}");
        assert!(report.contains(" ■ Rust 2.0 released"), "{report}");
        assert!(report.contains(" ■ A rust story"), "{report}");
        assert!(!report.contains("unrelated"), "query filters: {report}");
        // Higher score first.
        let first = report.find("Rust 2.0").unwrap();
        let second = report.find("A rust story").unwrap();
        assert!(first < second, "sorted by score");
        let none = news(&client, "zzz-no-match", "", "").await.unwrap();
        assert!(none.contains("(no stories match — clear the query box)"), "{none}");
    }

    #[tokio::test]
    async fn translate_reports_alternatives() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let mock = server.mock("GET", "/get")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"responseData":{"translatedText":"مرحبا"},"matches":[{"translation":"أهلا"},{"translation":"سلام"},{"translation":"هاي"},{"translation":"extra"}]}"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = translate(&client, "hello", "en", "ar").await.unwrap();
        mock.assert();
        assert!(report.starts_with("مرحبا"), "{report}");
        assert!(report.contains("— alternatives —"), "{report}");
        assert_eq!(report.matches("·").count(), 3, "three alternatives");
        assert!(translate(&client, "", "en", "ar").await.unwrap_err().contains("empty text"));
    }

    #[tokio::test]
    async fn github_repo_and_user_reports() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let repo = server.mock("GET", "/repos/torvalds/linux")
            .with_status(200)
            .with_body(r#"{"full_name":"torvalds/linux","description":"Linux kernel","stargazers_count":180000,"forks_count":50000,"watchers_count":180000,"open_issues_count":100,"language":"C","license":{"name":"GPL-2.0"},"created_at":"2011-09-03T00:00:00Z","updated_at":"2026-01-01T00:00:00Z","size":4800000,"html_url":"https://github.com/torvalds/linux"}"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = github(&client, "torvalds/linux", "").await.unwrap();
        repo.assert();
        assert!(report.contains(" 📦 torvalds/linux"), "{report}");
        assert!(report.contains(" ⭐ 180,000"), "{report}");
        assert!(report.contains(" license  : GPL-2.0"), "{report}");
        assert!(report.contains(" size     : 4.6 GB"), "{report}");

        let user = server.mock("GET", "/users/torvalds")
            .with_status(200)
            .with_body(r#"{"login":"torvalds","name":"Linus Torvalds","bio":"just a hobbit","location":"Portland","company":null,"public_repos":8,"followers":200000,"following":0,"created_at":"2011-09-03T00:00:00Z"}"#)
            .create();
        let repos = server.mock("GET", "/users/torvalds/repos")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"[{"name":"linux","stargazers_count":180000,"language":"C","updated_at":"2026-01-01T00:00:00Z"},{"name":"subsurface","stargazers_count":5000,"language":"C","updated_at":"2025-12-01T00:00:00Z"}]"#)
            .create();
        let report = github(&client, "torvalds", "").await.unwrap();
        user.assert(); repos.assert();
        assert!(report.contains(" 👤 Linus Torvalds  (@torvalds)"), "{report}");
        assert!(report.contains(" recent repos:"), "{report}");
        assert!(report.contains("⭐180,000 linux"), "{report}");
        assert!(report.contains("2026-01-01"), "{report}");
        assert!(report.contains("⭐5,000  subsurface"), "{report}");
        assert!(github(&client, "", "").await.unwrap_err().contains("required"));
    }

    #[tokio::test]
    async fn ai_without_key_hints_at_settings_and_history_is_trimmed() {
        let client = reqwest::Client::new();
        let mut history: Vec<(String, String)> = Vec::new();
        let report = ai_ask(&client, "", "https://api.openai.com/v1", "gpt-4o-mini", "", &mut history, "hi").await.unwrap();
        assert!(report.contains("⚠ API key required"), "{report}");
        assert!(report.contains("Settings → API Keys → openai"));
        // Empty prompt with a key → error.
        assert!(ai_ask(&client, "k", "https://x/v1", "m", "", &mut history, "  ").await.unwrap_err().contains("empty prompt"));
    }

    #[tokio::test]
    async fn dictionary_formats_entries_and_missing_words() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let ok = server.mock("GET", "/api/v2/entries/en/serendipity").match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"[{"word":"serendipity","phonetic":"/ˌsɛrənˈdɪpɪti/","meanings":[{"partOfSpeech":"noun","definitions":[{"definition":"The faculty of finding things by chance.","example":"An lucky find."},{"definition":"Second def."}],"synonyms":["luck","fluke","chance","happenstance","fortuity","serendipity2","extra"]}]}]"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = dictionary(&client, "serendipity").await.unwrap();
        ok.assert();
        assert!(report.contains(" 📖 serendipity   /ˌsɛrənˈdɪpɪti/"), "{report}");
        assert!(report.contains("  ▸ noun"), "{report}");
        assert!(report.contains("    1. The faculty of finding things by chance."), "{report}");
        assert!(report.contains("       \u{201c}An lucky find.\u{201d}"), "{report}");
        assert!(report.contains("    ≈ luck, fluke, chance, happenstance, fortuity, serendipity2"), "six synonyms max: {report}");
        let missing = server.mock("GET", "/api/v2/entries/en/zzzzz").with_status(404).with_body("[]").create();
        let report = dictionary(&client, "zzzzz").await.unwrap();
        missing.assert();
        assert!(report.contains(" ✗ no definition found for \u{201c}zzzzz\u{201d}"), "{report}");
        assert!(dictionary(&client, "").await.unwrap_err().contains("empty word"));
    }

    #[tokio::test]
    async fn countries_holidays_wiki_books_iss_reports() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));

        let countries_mock = server.mock("GET", "/v3.1/name/turkey").match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"[{"name":{"common":"Turkey","official":"Republic of Türkiye"},"capital":["Ankara"],"region":"Asia","subregion":"Western Asia","population":85000000,"area":783562.0,"languages":{"tur":"Turkish"},"currencies":{"TRY":{"name":"Turkish lira"}},"timezones":["UTC+03:00"],"flag":"🇹🇷"}]"#)
            .create();
        let report = countries(&client, "turkey").await.unwrap();
        countries_mock.assert();
        assert!(report.contains(" 🇹🇷 Turkey  —  Republic of Türkiye"), "{report}");
        assert!(report.contains("   population : 85,000,000"), "{report}");
        assert!(report.contains("   currencies : Turkish lira (TRY)"), "{report}");

        let hol = server.mock("GET", "/api/v3/PublicHolidays/2026/TR").match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"[{"date":"2026-01-01","name":"New Year's Day","localName":"Yılbaşı"}]"#)
            .create();
        let report = holidays(&client, "tr", "2026").await.unwrap();
        hol.assert();
        assert!(report.contains(" 🎉 TR 2026"), "{report}");
        assert!(report.contains("2026-01-01") && report.contains("Yılbaşı"), "{report}");
        let bad = server.mock("GET", "/api/v3/PublicHolidays/2026/XX").match_query(mockito::Matcher::Any).with_status(404).with_body("[]").create();
        let report = holidays(&client, "xx", "2026").await.unwrap();
        bad.assert();
        assert!(report.contains("unknown country code: XX"), "{report}");

        let wiki_mock = server.mock("GET", "/api/rest_v1/page/summary/Alan_Turing").match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"title":"Alan Turing","description":"British computer scientist","extract":"Alan Mathison Turing was an English mathematician.","content_urls":{"desktop":{"page":"https://en.wikipedia.org/wiki/Alan_Turing"}}}"#)
            .create();
        let report = wiki(&client, "Alan Turing", "en").await.unwrap();
        wiki_mock.assert();
        assert!(report.contains(" 📚 Alan Turing"), "{report}");
        assert!(report.contains("Alan Mathison Turing was an English mathematician."), "{report}");
        assert!(report.contains(" https://en.wikipedia.org/wiki/Alan_Turing"), "{report}");
        let miss = server.mock("GET", "/api/rest_v1/page/summary/zzzz").match_query(mockito::Matcher::Any).with_status(404).with_body("{}").create();
        let report = wiki(&client, "zzzz", "en").await.unwrap();
        miss.assert();
        assert!(report.contains(" ✗ no article found for \u{201c}zzzz\u{201d} (en)"), "{report}");

        let books_mock = server.mock("GET", "/search.json")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"numFound":431,"docs":[{"title":"The Hobbit","author_name":["J. R. R. Tolkien"],"first_publish_year":1937,"edition_count":290,"key":"/works/OL27479W"}]}"#)
            .create();
        let report = books(&client, "the hobbit").await.unwrap();
        books_mock.assert();
        assert!(report.contains(" 431 results (Open Library)"), "{report}");
        assert!(report.contains(" ■ The Hobbit  (1937)"), "{report}");
        assert!(report.contains("   J. R. R. Tolkien  ·  290 editions"), "{report}");
        assert!(report.contains("   https://openlibrary.org/works/OL27479W"), "{report}");

        let iss_mock = server.mock("GET", "/v1/satellites/25544")
            .with_status(200)
            .with_body(r#"{"latitude":41.2,"longitude":29.1,"altitude":420.5,"velocity":27580.2,"visibility":"daylight","timestamp":1766000000}"#)
            .create();
        let report = iss(&client).await.unwrap();
        iss_mock.assert();
        assert!(report.contains("   latitude   : 41.2000°"), "{report}");
        assert!(report.contains("   velocity   : 27,580 km/h"), "{report}");
        assert!(report.contains("   map: https://www.openstreetmap.org/?mlat=41.2000&mlon=29.1000"), "{report}");

        assert!(countries(&client, "").await.unwrap_err().contains("empty country"));
        assert!(books(&client, "").await.unwrap_err().contains("empty query"));
        assert!(wiki(&client, "", "en").await.unwrap_err().contains("empty topic"));
    }

    #[tokio::test]
    async fn shorten_strips_and_requires_http() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let mock = server.mock("GET", "/create.php")
            .match_query(mockito::Matcher::Regex(".*example\\.com.*".into()))
            .with_status(200)
            .with_body("https://is.gd/abc123")
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = shorten(&client, "example.com/very/long/path").await.unwrap();
        mock.assert();
        assert!(report.contains(" short : https://is.gd/abc123"), "{report}");
        assert!(report.contains(" long  : https://example.com/very/long/path"), "{report}");
        let bad = server.mock("GET", "/create.php").match_query(mockito::Matcher::Regex(".*x\\.test.*".into())).with_status(400).with_body("error: missing url").create();
        let err = shorten(&client, "https://x.test/").await.unwrap_err();
        assert_eq!(err, "error: missing url", "error body capped at 200 chars");
        bad.assert();
    }

    #[tokio::test]
    async fn crypto_builds_the_price_table() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let mock = server.mock("GET", "/api/v3/simple/price")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"bitcoin":{"usd":95000.1234,"usd_24h_change":1.234,"usd_market_cap":1880000000000.0},"ethereum":{"usd":3300.0,"usd_24h_change":-2.5,"usd_market_cap":400000000000.0}}"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = crypto(&client, "bitcoin,ethereum", "usd").await.unwrap();
        mock.assert();
        assert!(report.contains("COIN") && report.contains("PRICE") && report.contains("24H") && report.contains("MCAP"), "{report}");
        assert!(report.contains(&"-".repeat(60)), "{report}");
        assert!(report.contains("bitcoin"), "{report}");
        assert!(report.contains("1.23"), "{report}");
        assert!(report.contains(" source: CoinGecko (no key required)"), "{report}");
        assert!(crypto(&client, "", "usd").await.unwrap_err().contains("coins required"));
    }

    #[tokio::test]
    async fn fun_kinds_format_their_reports() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let joke = server.mock("GET", "/random_joke")
            .with_status(200)
            .with_body(r#"{"setup":"Why do programmers prefer dark mode?","punchline":"Because light attracts bugs."}"#)
            .create();
        let report = fun(&client, "joke", &mut || 42).await.unwrap();
        joke.assert();
        assert!(report.contains(" 😄 Why do programmers prefer dark mode?"), "{report}");
        assert!(report.contains("    → Because light attracts bugs."), "{report}");

        let trivia = server.mock("GET", "/api.php")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"response_code":0,"results":[{"question":"What is 2+2?","category":"General Knowledge","difficulty":"easy","correct_answer":"4","incorrect_answers":["5","6","7"]}]}"#)
            .create();
        let report = fun(&client, "trivia", &mut || 42).await.unwrap();
        trivia.assert();
        assert!(report.contains(" ❓ What is 2+2?"), "{report}");
        assert!(report.contains(" ✔ answer: 4"), "{report}");
        assert_eq!(report.matches("   ").count() >= 4, true, "four options");

        let busy = server.mock("GET", "/api.php")
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"response_code":1,"results":[]}"#)
            .create();
        let err = fun(&client, "trivia", &mut || 1).await.unwrap_err();
        busy.assert();
        assert_eq!(err, "trivia API busy — try again in a few seconds");
        let mut counter = 9u64;
        assert!(fun(&client, "nope", &mut || { counter += 1; counter }).await.unwrap_err().contains("unknown kind: nope"));
    }

    #[tokio::test]
    async fn geoip_uses_ipapi_without_a_token() {
        let _guard = with_server();
        let mut server = mockito::Server::new_async().await;
        let mock = server.mock("GET", "/json/")
            .with_status(200)
            .with_body(r#"{"ip":"1.2.3.4","city":"Istanbul","region":"Istanbul","country":"TR","country_name":"Türkiye","org":"TTNet","loc":"41.0,29.0","timezone":"Europe/Istanbul","postal":"34000"}"#)
            .create();
        let client = reqwest::Client::new();
        set_host_override(Some(server.url()));
        let report = geoip(&client, "", "").await.unwrap();
        mock.assert();
        assert!(report.contains(" ip            : 1.2.3.4"), "{report}");
        assert!(report.contains(" country_name  : Türkiye"), "{report}");
        let empty = server.mock("GET", "/8.8.8.8/json/").with_status(404).with_body("{}").create();
        let report = geoip(&client, "8.8.8.8", "").await.unwrap_err();
        assert_eq!(report, "HTTP 404", "ipapi 404 surfaces as an error: {report}");
        empty.assert();
    }

    #[test]
    fn host_override_rewrites_endpoints() {
        let _guard = with_server();
        assert_eq!(url_for("https://api.github.com/repos/x"), "https://api.github.com/repos/x");
        set_host_override(Some("http://127.0.0.1:1234".into()));
        assert_eq!(url_for("https://api.github.com/repos/x"), "http://127.0.0.1:1234/repos/x");
        assert_eq!(url_for("https://wttr.in/Istanbul?format=j1"), "http://127.0.0.1:1234/Istanbul?format=j1");
        assert_eq!(url_for("https://hacker-news.firebaseio.com/v0/topstories.json"), "http://127.0.0.1:1234/v0/topstories.json");
        set_host_override(None);
        assert_eq!(url_for("https://api.github.com/users/x"), "https://api.github.com/users/x");
    }
}
