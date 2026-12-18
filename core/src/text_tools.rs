//! Text tools: counter, transform, diff, encode/decode, JSON tools, regex
//! tester and URL analyzer — same reports and quirks as the original Python
//! tools (Arabic word splitting, `str.title()` casing, morse table, …).

use std::collections::HashMap;

use similar::{TextDiff, udiff::UnifiedDiff};
use url::Url;

use crate::util::title_case;

// ─── Text Counter ────────────────────────────────────────────────────────────

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ('\u{0600}'..='\u{06FF}').contains(&ch)
}

fn strip_non_word(word: &str) -> String {
    word.chars().filter(|c| is_word_char(*c)).collect()
}

/// The counter report, including the top-5 word list (words longer than
/// 3 characters, non-letters stripped, Arabic kept).
pub fn count_text(text: &str) -> String {
    let text = text.trim_end_matches('\n');
    let words: Vec<&str> = text.split_whitespace().collect();
    let sentences = text
        .split(['.', '!', '?', '؟'])
        .filter(|part| !part.trim().is_empty())
        .count();
    let paragraphs = text.split("\n\n").filter(|part| !part.trim().is_empty()).count();
    let without_spaces = text.chars().filter(|c| *c != ' ' && *c != '\n').count();

    let mut freq: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for word in &words {
        let key = strip_non_word(&word.to_lowercase());
        if key.chars().count() > 3 {
            if !freq.contains_key(&key) {
                order.push(key.clone());
            }
            *freq.entry(key).or_insert(0) += 1;
        }
    }
    // Stable sort by count, like Python's sorted().
    let mut ranked: Vec<(String, usize)> = order.into_iter()
        .map(|k| { let c = freq[&k]; (k, c) })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let top: Vec<String> = ranked.iter().take(5).map(|(k, v)| format!("{k}({v})")).collect();

    let reading = std::cmp::max(1, (words.len() as f64 / 200.0).round() as i64);
    let speaking = std::cmp::max(1, (words.len() as f64 / 130.0).round() as i64);
    let unique: usize = words.iter().map(|w| w.to_lowercase()).collect::<std::collections::BTreeSet<_>>().len();
    format!(
        " characters      : {}\n without spaces  : {}\n words           : {}\n unique words    : {}\n lines           : {}\n sentences       : {}\n paragraphs      : {}\n reading time    : {} min\n speaking time   : {} min\n top words       : {}",
        text.chars().count(),
        without_spaces,
        words.len(),
        unique,
        if text.is_empty() { 0 } else { text.matches('\n').count() + 1 },
        sentences,
        paragraphs,
        reading,
        speaking,
        if top.is_empty() { "-".into() } else { top.join(", ") },
    )
}

// ─── Text Transform ──────────────────────────────────────────────────────────

fn snake_case(s: &str) -> String {
    // [\s\-]+ → "_" then lowercase (the original's regex behaviour).
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in s.trim().chars() {
        if ch.is_whitespace() || ch == '-' {
            if !prev_sep {
                out.push('_');
            }
            prev_sep = true;
        } else {
            out.push(ch);
            prev_sep = false;
        }
    }
    out.to_lowercase()
}

fn kebab_case(s: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in s.trim().chars() {
        if ch.is_whitespace() || ch == '_' {
            if !prev_sep {
                out.push('-');
            }
            prev_sep = true;
        } else {
            out.push(ch);
            prev_sep = false;
        }
    }
    out.to_lowercase()
}

fn camel_case(s: &str) -> String {
    // [\s_\-]+(\w) → uppercase of the captured letter.
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in s.trim().chars() {
        if ch.is_whitespace() || ch == '_' || ch == '-' {
            prev_sep = true;
        } else if prev_sep {
            out.extend(ch.to_uppercase());
            prev_sep = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in s.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// The twelve buttons of the Text Transform tool, in the original's order.
pub const TRANSFORM_OPS: [&str; 12] = [
    "UPPER", "lower", "Title", "Reverse", "Sort", "Unique", "Trim", "No blanks",
    "snake_case", "kebab-case", "camelCase", "Slugify",
];

pub fn transform(op: &str, text: &str) -> Result<String, String> {
    let text = text.trim_end_matches('\n');
    let value = match op {
        "UPPER" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "Title" => title_case(text),
        "Reverse" => text.chars().rev().collect(),
        "Sort" => {
            let mut lines: Vec<&str> = text.split('\n').collect();
            lines.sort();
            lines.join("\n")
        }
        "Unique" => {
            let mut seen = std::collections::BTreeSet::new();
            let mut out = Vec::new();
            for line in text.split('\n') {
                if seen.insert(line.to_string()) {
                    out.push(line);
                }
            }
            out.join("\n")
        }
        "Trim" => text.split('\n').map(|l| l.trim()).collect::<Vec<_>>().join("\n"),
        "No blanks" => text.split('\n').filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n"),
        "snake_case" => snake_case(text),
        "kebab-case" => kebab_case(text),
        "camelCase" => camel_case(text),
        "Slugify" => slugify(text),
        other => return Err(format!("unknown transform: {other}")),
    };
    Ok(value)
}

// ─── Text Diff ───────────────────────────────────────────────────────────────

/// Similarity like `difflib.SequenceMatcher.ratio()` (2·matched / total) plus
/// a unified diff with two context lines and A/B headers.
pub fn diff_text(a: &str, b: &str) -> String {
    let a_text = a.trim_end_matches('\n');
    let b_text = b.trim_end_matches('\n');
    let char_diff = TextDiff::from_chars(a_text, b_text);
    let ratio = char_diff.ratio();

    let line_diff = TextDiff::from_lines(a_text, b_text);
    let unified = UnifiedDiff::from_text_diff(&line_diff)
        .context_radius(2)
        .header("A", "B")
        .to_string();
    let body = if unified.trim().is_empty() {
        "identical ✓".to_string()
    } else {
        unified.trim_end().to_string()
    };
    format!("similarity: {:.1}%\n{}\n{}", ratio * 100.0, "-".repeat(40), body)
}

// ─── Encode / Decode ─────────────────────────────────────────────────────────

/// The morse table of the original (space maps to "/").
pub const MORSE: [(&str, &str); 45] = [
    ("A", ".-"), ("B", "-..."), ("C", "-.-."), ("D", "-.."), ("E", "."), ("F", "..-."),
    ("G", "--."), ("H", "...."), ("I", ".."), ("J", ".---"), ("K", "-.-"), ("L", ".-.."),
    ("M", "--"), ("N", "-."), ("O", "---"), ("P", ".--."), ("Q", "--.-"), ("R", ".-."),
    ("S", "..."), ("T", "-"), ("U", "..-"), ("V", "...-"), ("W", ".--"), ("X", "-..-"),
    ("Y", "-.--"), ("Z", "--.."), ("0", "-----"), ("1", ".----"), ("2", "..---"),
    ("3", "...--"), ("4", "....-"), ("5", "....."), ("6", "-...."), ("7", "--..."),
    ("8", "---.."), ("9", "----."), (".", ".-.-.-"), (",", "--..--"), ("?", "..--.."),
    ("!", "-.-.--"), ("/", "-..-."), ("-", "-....-"), ("(", "-.--."), (")", "-.--.-"),
    (" ", "/"),
];

pub const ENCODE_FORMATS: [&str; 7] =
    ["Base64", "URL", "HTML", "Hex", "Binary", "Morse", "ROT13"];

fn morse_encode(s: &str) -> String {
    s.chars()
        .map(|ch| {
            let upper = ch.to_uppercase().next().unwrap_or(ch).to_string();
            MORSE.iter().find(|(k, _)| *k == upper).map(|(_, v)| v.to_string()).unwrap_or("?".into())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn morse_decode(s: &str) -> String {
    s.split_whitespace()
        .map(|token| {
            MORSE.iter().find(|(_, v)| *v == token).map(|(k, _)| k.to_string()).unwrap_or("?".into())
        })
        .collect()
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for byte in s.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#x27;")
}

fn html_unescape(s: &str) -> String {
    // Numeric entities plus the common named ones (the original used the full
    // html5 table; the set here covers everything the other tools produce).
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi) = s[i..].find(';') {
                let entity = &s[i + 1..i + semi];
                let replacement = if let Some(num) = entity.strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                {
                    u32::from_str_radix(num, 16).ok().and_then(char::from_u32)
                } else if let Some(num) = entity.strip_prefix('#') {
                    num.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    match entity {
                        "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'),
                        "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some('\u{a0}'),
                        _ => None,
                    }
                };
                if let Some(ch) = replacement {
                    out.push(ch);
                    i += semi + 1;
                    continue;
                }
            }
        }
        out.push(s[i..].chars().next().unwrap());
        i += s[i..].chars().next().unwrap().len_utf8();
    }
    out
}

fn rot13(s: &str) -> String {
    s.chars()
        .map(|ch| match ch {
            'a'..='m' | 'A'..='M' => ((ch as u8) + 13) as char,
            'n'..='z' | 'N'..='Z' => ((ch as u8) - 13) as char,
            other => other,
        })
        .collect()
}

/// Encode in one of the seven formats (UTF-8 everywhere, like the original).
pub fn encode_text(format: &str, text: &str) -> Result<String, String> {
    let text = text.trim_end_matches('\n');
    Ok(match format {
        "Base64" => base64_encode_str(text),
        "URL" => url_encode(text),
        "HTML" => html_escape(text),
        "Hex" => hex::encode(text.as_bytes()),
        "Binary" => text.bytes().map(|b| format!("{b:08b}")).collect::<Vec<_>>().join(" "),
        "Morse" => morse_encode(text),
        "ROT13" => rot13(text),
        other => return Err(format!("unknown format: {other}")),
    })
}

/// Decode one of the seven formats; undecodable bytes become U+FFFD, like
/// Python's `errors="replace"`.
pub fn decode_text(format: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    let lossy = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
    Ok(match format {
        "Base64" => {
            let padded = match text.len() % 4 {
                2 => format!("{text}=="),
                3 => format!("{text}="),
                _ => text.to_string(),
            };
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(padded.as_bytes())
                .map_err(|e| e.to_string())?;
            lossy(bytes)
        }
        "URL" => percent_decode(text),
        "HTML" => html_unescape(text),
        "Hex" => {
            let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = hex::decode(&clean).map_err(|e| e.to_string())?;
            lossy(bytes)
        }
        "Binary" => {
            let mut bytes = Vec::new();
            for token in text.split_whitespace() {
                let byte = u8::from_str_radix(token, 2)
                    .map_err(|_| format!("invalid binary token: {token}"))?;
                bytes.push(byte);
            }
            lossy(bytes)
        }
        "Morse" => morse_decode(text),
        "ROT13" => rot13(text),
        other => return Err(format!("unknown format: {other}")),
    })
}

use base64::Engine as _;

fn base64_encode_str(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s.as_bytes())
}

// ─── JSON Tools ──────────────────────────────────────────────────────────────

fn json_type_name(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "NoneType",
        serde_json::Value::Bool(_) => "bool",
        serde_json::Value::Number(n) => if n.is_i64() || n.is_u64() { "int" } else { "float" },
        serde_json::Value::String(_) => "str",
        serde_json::Value::Array(_) => "list",
        serde_json::Value::Object(_) => "dict",
    }
}

fn json_nodes(value: &serde_json::Value) -> usize {
    match value {
        serde_json::Value::Array(items) => 1 + items.iter().map(json_nodes).sum::<usize>(),
        serde_json::Value::Object(map) => 1 + map.values().map(json_nodes).sum::<usize>(),
        _ => 1,
    }
}

fn json_sort(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = serde_json::Map::new();
            for (key, child) in entries {
                sorted.insert(key, json_sort(child));
            }
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(json_sort).collect())
        }
        other => other,
    }
}

pub const JSON_ACTIONS: [&str; 4] = ["format", "minify", "sort", "validate"];

/// Format / minify / sort keys / validate — errors carry the line and column.
pub fn json_action(action: &str, text: &str) -> Result<String, String> {
    let parsed: Result<serde_json::Value, serde_json::Error> = serde_json::from_str(text);
    match parsed {
        Err(error) => {
            let message = error.to_string();
            let short = match message.find(" at line") {
                Some(idx) => message[..idx].to_string(),
                None => message,
            };
            Ok(format!("✗ invalid JSON\nline {}, col {}: {}", error.line(), error.column(), short))
        }
        Ok(value) => Ok(match action {
            "format" => serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?,
            "minify" => serde_json::to_string(&value).map_err(|e| e.to_string())?,
            "sort" => serde_json::to_string_pretty(&json_sort(value)).map_err(|e| e.to_string())?,
            "validate" => {
                let mut head = format!("✓ valid JSON\ntype   : {}", json_type_name(&value));
                if let serde_json::Value::Object(map) = &value {
                    let keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
                    let joined = keys.join(", ");
                    let cut = joined.char_indices().nth(300).map(|(i, _)| i).unwrap_or(joined.len());
                    head += &format!("\nnodes  : {}\ntop keys: {}", json_nodes(&value), &joined[..cut]);
                } else {
                    head += &format!("\nnodes  : {}", json_nodes(&value));
                }
                head
            }
            other => return Err(format!("unknown action: {other}")),
        }),
    }
}

// ─── Regex Tester ────────────────────────────────────────────────────────────

fn build_regex(pattern: &str, flags: &str) -> Result<regex::Regex, String> {
    let mut builder = regex::RegexBuilder::new(pattern);
    if flags.contains('i') {
        builder.case_insensitive(true);
    }
    if flags.contains('m') {
        builder.multi_line(true);
    }
    if flags.contains('s') {
        builder.dot_matches_new_line(true);
    }
    builder.build().map_err(|e| e.to_string())
}

/// Python-style repr of a string: single quotes.
fn py_repr(s: &str) -> String {
    format!("'{s}'")
}

/// The match list of the tester: up to 100 matches with spans, groups and
/// named groups, like the original.
pub fn regex_test(pattern: &str, flags: &str, text: &str) -> Result<String, String> {
    let rx = build_regex(pattern, flags)?;
    let text = text.trim_end_matches('\n');
    let mut lines = Vec::new();
    let matches: Vec<regex::Captures> = rx.captures_iter(text).take(100).collect();
    lines.push(format!("✓ {} match(es)", rx.find_iter(text).count()));
    lines.push("-".repeat(40));
    for (i, caps) in matches.iter().enumerate() {
        let whole = caps.get(0).unwrap();
        lines.push(format!("{:>3}. [{}:{}]  {}", i + 1, whole.start(), whole.end(), py_repr(whole.as_str())));
        let groups: Vec<String> = caps.iter().skip(1)
            .map(|g| g.map(|m| py_repr(m.as_str())).unwrap_or_else(|| "None".into()))
            .collect();
        if !groups.is_empty() {
            lines.push(format!("      groups: ({})", groups.join(", ")));
        }
        let named: Vec<String> = rx.capture_names().flatten()
            .map(|name| {
                let value = caps.name(name).map(|m| py_repr(m.as_str())).unwrap_or_else(|| "None".into());
                format!("'{name}': {value}")
            })
            .collect();
        if !named.is_empty() {
            lines.push(format!("      named : {{{}}}", named.join(", ")));
        }
    }
    Ok(lines.join("\n"))
}

/// Replace with a count, like `re.subn`. Back-references work in both the
/// Python (`\1`) and Rust (`$1`) styles.
pub fn regex_replace(pattern: &str, flags: &str, replacement: &str, text: &str) -> Result<String, String> {
    let rx = build_regex(pattern, flags)?;
    let text = text.trim_end_matches('\n');
    let count = rx.find_iter(text).count();
    let replaced = rx.replace_all(text, crate::util::py_backrefs_to_rust(replacement)).into_owned();
    Ok(format!("✓ {count} replacement(ies)\n{}\n{}", "-".repeat(40), replaced))
}

// ─── URL Analyzer ────────────────────────────────────────────────────────────

/// Parse a URL: components plus query parameters (blank values dropped, like
/// `parse_qs`) and the percent-decoded path.
pub fn analyze_url(input: &str) -> Result<String, String> {
    let url = Url::parse(input.trim()).map_err(|e| e.to_string())?;
    let mut lines = vec![
        format!(" scheme   : {}", url.scheme()),
        format!(" host     : {}", url.host_str().unwrap_or("")),
        format!(
            " port     : {}",
            url.port().map(|p| p.to_string()).unwrap_or_else(|| "(default)".into())
        ),
        format!(" user     : {}", if url.username().is_empty() { "-".into() } else { url.username().to_string() }),
        format!(" path     : {}", if url.path().is_empty() || url.path() == "/" { "/".into() } else { url.path().to_string() }),
        format!(" fragment : {}", url.fragment().unwrap_or("-")),
        String::new(),
        String::from(" query parameters:"),
    ];
    if let Some(query) = url.query() {
        let mut params: Vec<(String, Vec<String>)> = Vec::new();
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if value.is_empty() {
                continue; // parse_qs drops blank values
            }
            match params.iter_mut().find(|(k, _)| *k == key) {
                Some((_, values)) => values.push(value.into_owned()),
                None => params.push((key.into_owned(), vec![value.into_owned()])),
            }
        }
        if params.is_empty() {
            lines.push("   (none)".into());
        }
        for (key, values) in &params {
            lines.push(format!("   {:<16} = {}", key, values.join(", ")));
        }
    } else {
        lines.push("   (none)".into());
    }
    lines.push(String::new());
    lines.push(format!(" decoded path : {}", percent_decode(url.path())));
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_matches_the_original_layout() {
        let report = count_text("Hello world.\n\nSecond paragraph here!你好");
        for label in ["characters", "words", "unique words", "lines", "sentences",
            "paragraphs", "reading time", "speaking time", "top words"] {
            assert!(report.contains(label), "missing {label}");
        }
        assert!(report.contains("lines           : 3"));
        assert!(report.contains("sentences       : 3"));
        assert!(report.contains("paragraphs      : 2"));
        assert!(report.contains("reading time    : 1 min"));
    }

    #[test]
    fn counter_top_words_skip_short_and_keep_arabic() {
        let report = count_text("the and the and a ab abc apple apple banana الحياة");
        assert!(report.contains("apple(2)"), "{report}");
        assert!(!report.contains("the("), "words of length <= 3 are skipped");
        assert!(report.contains("الحياة(1)"), "Arabic words count: {report}");
    }

    #[test]
    fn counter_empty_text_is_zeroed() {
        let report = count_text("");
        assert!(report.contains("words           : 0"));
        assert!(report.contains("lines           : 0"));
        assert!(report.contains("top words       : -"));
    }

    #[test]
    fn transform_all_twelve_ops() {
        assert_eq!(transform("UPPER", "abc").unwrap(), "ABC");
        assert_eq!(transform("lower", "ABC").unwrap(), "abc");
        assert_eq!(transform("Title", "hello world foo-bar").unwrap(), "Hello World Foo-Bar");
        assert_eq!(transform("Reverse", "abc").unwrap(), "cba");
        assert_eq!(transform("Sort", "b\na\nc").unwrap(), "a\nb\nc");
        assert_eq!(transform("Unique", "a\nb\na\nc").unwrap(), "a\nb\nc");
        assert_eq!(transform("Trim", " a \n b ").unwrap(), "a\nb");
        assert_eq!(transform("No blanks", "a\n\nb\n  \nc").unwrap(), "a\nb\nc");
        assert_eq!(transform("snake_case", "Hello World-Test").unwrap(), "hello_world_test");
        assert_eq!(transform("kebab-case", "Hello World_Test").unwrap(), "hello-world-test");
        assert_eq!(transform("camelCase", "hello world_test-x").unwrap(), "helloWorldTestX");
        assert_eq!(transform("Slugify", "Hello, World! 123").unwrap(), "hello-world-123");
        assert!(transform("nope", "x").is_err());
    }

    #[test]
    fn diff_reports_similarity_and_hunks() {
        let report = diff_text("a\nb\nc\n", "a\nx\nc\n");
        assert!(report.starts_with("similarity: "), "{report}");
        assert!(report.contains("--- A") && report.contains("+++ B"));
        assert!(report.contains("@@"));
        assert!(report.contains("-b") && report.contains("+x"));
        let same = diff_text("same\ntext\n", "same\ntext\n");
        assert!(same.contains("identical ✓"), "{same}");
        assert!(same.starts_with("similarity: 100.0%"), "{same}");
    }

    #[test]
    fn encode_decode_all_formats() {
        for format in ENCODE_FORMATS.iter().filter(|f| **f != "Morse") {
            let round = decode_text(format, &encode_text(format, "Hello, مرحبا 123!").unwrap()).unwrap();
            assert_eq!(round, "Hello, مرحبا 123!", "round trip failed for {format}");
        }
        // Morse is uppercase-only (like the original): lowercase and Arabic
        // become "?" and the case is lost, uppercase text round trips.
        let morse = encode_text("Morse", "SOS 1").unwrap();
        assert_eq!(morse, "... --- ... / .----");
        assert_eq!(decode_text("Morse", &morse).unwrap(), "SOS 1");
        assert_eq!(decode_text("Morse", &encode_text("Morse", "hello, مرحبا!").unwrap()).unwrap(),
            "HELLO, ?????!", "space → / → space, unknown chars → ?");
        assert_eq!(encode_text("Base64", "hello").unwrap(), "aGVsbG8=");
        assert_eq!(decode_text("Base64", "aGVsbG8").unwrap(), "hello", "padding tolerated");
        assert_eq!(encode_text("URL", "a b&c").unwrap(), "a%20b%26c");
        assert_eq!(decode_text("URL", "a%20b%26c").unwrap(), "a b&c");
        assert_eq!(encode_text("HTML", "<a \"b\" 'c'> &").unwrap(), "&lt;a &quot;b&quot; &#x27;c&#x27;&gt; &amp;");
        assert_eq!(decode_text("HTML", "&lt;a&gt; &amp; &#x27; &#9829;").unwrap(), "<a> & ' ♥");
        assert_eq!(encode_text("Hex", "Hi").unwrap(), "4869");
        assert_eq!(encode_text("Binary", "Hi").unwrap(), "01001000 01101001");
        assert_eq!(encode_text("Morse", "SOS").unwrap(), "... --- ...");
        assert_eq!(encode_text("Morse", "A B").unwrap(), ".- / -...", "space becomes /");
        assert_eq!(encode_text("ROT13", "Hello").unwrap(), "Uryyb");
        assert!(decode_text("Hex", "zz").is_err());
        assert!(decode_text("Binary", "abc").is_err());
    }

    #[test]
    fn decode_replaces_broken_utf8() {
        assert!(decode_text("Hex", "ff").unwrap().contains('\u{FFFD}'));
    }

    #[test]
    fn json_actions() {
        let pretty = json_action("format", "{\"b\":1,\"a\":2}").unwrap();
        assert_eq!(pretty, "{\n  \"b\": 1,\n  \"a\": 2\n}", "format keeps key order");
        assert_eq!(json_action("minify", "{ \"b\": 1, \"a\": [1, 2] }").unwrap(), "{\"b\":1,\"a\":[1,2]}");
        let sorted = json_action("sort", "{\"b\":1,\"a\":{\"d\":4,\"c\":3}}").unwrap();
        assert!(sorted.find("\"a\"").unwrap() < sorted.find("\"b\"").unwrap(), "{sorted}");
        assert!(sorted.find("\"c\"").unwrap() < sorted.find("\"d\"").unwrap(), "recursively sorted");
        let valid = json_action("validate", "[1, 2]").unwrap();
        assert!(valid.contains("type   : list") && valid.contains("nodes  : 3"), "{valid}");
        let valid_obj = json_action("validate", "{\"x\": {\"y\": null}}").unwrap();
        assert!(valid_obj.contains("type   : dict") && valid_obj.contains("top keys: x"), "{valid_obj}");
        assert!(json_action("format", "{").unwrap().starts_with("✗ invalid JSON\nline 1, col "));
    }

    #[test]
    fn regex_test_lists_matches_and_groups() {
        let report = regex_test(r"(\w+)@(\w+)\.com", "", "a@b.com and c@d.com").unwrap();
        assert!(report.contains("✓ 2 match(es)"), "{report}");
        assert!(report.contains("[0:7]  'a@b.com'"), "{report}");
        assert!(report.contains("groups: ('a', 'b')"), "{report}");
        let named = regex_test(r"(?P<user>\w+)!", "", "hi!").unwrap();
        assert!(named.contains("named : {'user': 'hi'}"), "{named}");
        let many = regex_test("a", "", &"a".repeat(130)).unwrap();
        assert!(many.contains("✓ 130 match(es)"), "the header shows the full count");
        assert_eq!(many.lines().filter(|l| l.contains(". [") && l.trim_start().starts_with(|c: char| c.is_ascii_digit())).count(), 100, "only 100 matches listed");
    }

    #[test]
    fn regex_flags_and_replace() {
        assert!(regex_test("hello", "", "HELLO").unwrap().contains("0 match(es)"));
        assert!(regex_test("hello", "i", "HELLO").unwrap().contains("1 match(es)"));
        assert!(regex_test("^b$", "m", "a\nb\nc").unwrap().contains("1 match(es)"));
        assert!(regex_test("a.b", "s", "a\nb").unwrap().contains("1 match(es)"));
        let replaced = regex_replace("o", "", "0", "foo boo").unwrap();
        assert!(replaced.starts_with("✓ 4 replacement(ies)"), "{replaced}");
        assert!(replaced.contains("f00 b00"));
        let backref = regex_replace(r"(\w+)@example", "", r"<$1>", "omar@example x").unwrap();
        assert!(backref.contains("<omar> x"), "{backref}");
        assert!(regex_test("(", "", "x").unwrap_err().contains("regex"));
    }

    #[test]
    fn url_analyzer_breaks_down_components() {
        let report = analyze_url("https://user:pw@example.com:8443/a/b?x=1&y=2&z=#top").unwrap();
        for part in ["scheme   : https", "host     : example.com", "port     : 8443",
            "user     : user", "path     : /a/b", "fragment : top",
            "x                = 1", "y                = 2"] {
            // "z=" (blank value) is dropped like parse_qs does
            assert!(report.contains(part), "missing [{part}]\n{report}");
        }
        let decoded = analyze_url("https://example.com/a%20b").unwrap();
        assert!(decoded.contains("decoded path : /a b"), "{decoded}");
        let no_query = analyze_url("https://example.com").unwrap();
        assert!(no_query.contains("(none)"));
        assert!(analyze_url("not a url").is_err());
    }
}
