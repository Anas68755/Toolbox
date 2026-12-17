//! The tool registry: the same 11 sections and 63 tools as the original app.
//!
//! `title` is the English UI string and doubles as the translation key; the
//! front end translates it with the dictionaries extracted from the original.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Tool {
    pub id: &'static str,
    pub title: &'static str,
    pub section: &'static str,
    pub icon: &'static str,
    pub keywords: &'static str,
}

const fn tool(id: &'static str, title: &'static str, section: &'static str,
              icon: &'static str, keywords: &'static str) -> Tool {
    Tool { id, title, section, icon, keywords }
}

pub const SECTIONS: [&str; 11] = [
    "General", "System", "Files", "Text", "Security", "Media",
    "Calc & Time", "Productivity", "Developer", "APIs", "Data",
];

pub static TOOLS: [Tool; 63] = [
    // General
    tool("dashboard", "Dashboard", "General", "📊", "cpu ram monitor"),
    tool("settings", "Settings", "General", "⚙️", "language theme config"),
    tool("about", "About", "General", "ℹ️", "version help"),
    // System
    tool("sysinfo", "System Information", "System", "🖥️", "cpu memory disk battery"),
    tool("procs", "Process Manager", "System", "🧩", "kill task pid"),
    tool("network", "Network Info", "System", "🌐", "ip ping local public"),
    tool("dns", "DNS Lookup", "System", "🔎", "domain resolve host"),
    tool("headers", "HTTP Headers", "System", "📨", "inspect response"),
    tool("tz", "Time Zones", "System", "🕓", "timezone utc convert"),
    // Files
    tool("organizer", "File Organizer", "Files", "🗂️", "sort extension usb"),
    tool("dupes", "Duplicate Finder", "Files", "👯", "duplicate hash"),
    tool("rename", "Bulk Rename", "Files", "✏️", "batch prefix suffix"),
    tool("splitmerge", "Split & Merge", "Files", "✂️", "chunk join parts"),
    tool("checksum", "Checksum", "Files", "🔐", "md5 sha256 verify"),
    tool("zip", "ZIP Tools", "Files", "🗜️", "compress extract archive"),
    tool("b64file", "Base64 File", "Files", "📦", "encode decode binary"),
    tool("csvjson", "CSV ⇄ JSON", "Files", "🔁", "convert table"),
    // Text
    tool("counter", "Text Counter", "Text", "🔢", "words chars reading time"),
    tool("transform", "Text Transform", "Text", "🔤", "upper lower sort unique"),
    tool("diff", "Text Diff", "Text", "📑", "compare changes"),
    tool("encode", "Encode / Decode", "Text", "🧬", "base64 url hex binary morse"),
    tool("jsontools", "JSON Tools", "Text", "{}", "format minify validate"),
    tool("regex", "Regex Tester", "Text", "🪄", "pattern match groups"),
    tool("urlan", "URL Analyzer", "Text", "🔗", "query params parse"),
    // Security
    tool("vault", "Vault", "Security", "🛡️",
         "password manager encrypted secrets safe store keeper"),
    tool("password", "Password Generator", "Security", "🔑", "entropy strong random"),
    tool("hash", "Text Hash", "Security", "#️⃣", "md5 sha"),
    tool("uuidgen", "UUID Generator", "Security", "🆔", "guid v4 v1"),
    // Media
    tool("color", "Color Converter", "Media", "🎨", "hex rgb hsl"),
    tool("palette", "Color Palette", "Media", "🖌️", "harmony scheme"),
    tool("qr", "QR Code", "Media", "🔳", "barcode generate"),
    tool("image", "Image Tools", "Media", "🖼️", "resize rotate grayscale convert"),
    // Calc & Time
    tool("calc", "Calculator", "Calc & Time", "🧮", "math ast safe"),
    tool("units", "Unit Converter", "Calc & Time", "📏", "length weight temperature"),
    tool("datetime", "Date & Time", "Calc & Time", "📅", "age difference timestamp"),
    tool("timer", "Timer", "Calc & Time", "⏱️", "stopwatch countdown"),
    tool("pomodoro", "Pomodoro", "Calc & Time", "🍅", "focus 25 5"),
    // Productivity
    tool("todo", "Todo List", "Productivity", "✅", "tasks checklist"),
    tool("notes", "Notes", "Productivity", "📝", "scratchpad memo"),
    tool("backup", "Backup", "Productivity", "💾", "export import settings"),
    // Developer
    tool("polybuild", "PolyBuild", "Developer", "🏗️", "build compile package exe apk"),
    tool("ports", "Port Scanner", "Developer", "📡", "scan tcp open"),
    tool("httpclient", "HTTP Client", "Developer", "🛰️", "request get post api"),
    tool("llm", "Local LLM", "Developer", "🦙",
         "gguf llama local ai chat offline model chatbot"),
    // APIs
    tool("weather", "Weather", "APIs", "⛅", "forecast temperature"),
    tool("currency", "Currency", "APIs", "💱", "exchange rate fx"),
    tool("translate", "Translate", "APIs", "🌍", "mymemory language"),
    tool("geoip", "GeoIP", "APIs", "📍", "ip location"),
    tool("github", "GitHub", "APIs", "🐙", "user repo"),
    tool("crypto", "Crypto Prices", "APIs", "₿", "bitcoin coingecko"),
    tool("news", "News", "APIs", "📰", "headlines newsapi"),
    tool("shorten", "URL Shortener", "APIs", "🔗", "is.gd tiny"),
    tool("fun", "Fun APIs", "APIs", "🎲", "joke advice cat activity"),
    tool("ai", "AI Assistant", "APIs", "🤖", "openai chat llm"),
    tool("dictionary", "Dictionary", "APIs", "📖", "define word meaning synonyms"),
    tool("countries", "Countries", "APIs", "🌐",
         "country capital population flag currency"),
    tool("holidays", "Public Holidays", "APIs", "🎉", "holiday calendar nager"),
    tool("wiki", "Wikipedia", "APIs", "📚", "article summary encyclopedia"),
    tool("books", "Books", "APIs", "📕", "openlibrary author isbn"),
    tool("iss", "ISS Tracker", "APIs", "🛰", "space station orbit position"),
    // Data
    tool("fake", "Fake Data", "Data", "🧪", "mock names emails"),
    tool("picker", "Random Picker", "Data", "🎯", "choose shuffle lottery"),
    tool("lorem", "Lorem Ipsum", "Data", "📄", "placeholder text"),
];

pub fn tools() -> &'static [Tool] {
    &TOOLS
}

pub fn tool_by_id(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

pub fn tools_in_section<'a>(section: &'a str) -> impl Iterator<Item = &'static Tool> + 'a {
    TOOLS.iter().filter(move |t| t.section == section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_matches_the_original_app() {
        // translations.json is generated from the original toolbox.py, so it
        // is an independent copy of the registry.
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../src/i18n/translations.json")).unwrap();
        let original = json["tools"].as_array().unwrap();
        assert_eq!(original.len(), TOOLS.len());
        for (ours, theirs) in TOOLS.iter().zip(original) {
            assert_eq!(ours.id, theirs["id"].as_str().unwrap(), "id");
            assert_eq!(ours.title, theirs["title"].as_str().unwrap(), "title of {}", ours.id);
            assert_eq!(ours.section, theirs["section"].as_str().unwrap(), "section of {}", ours.id);
            assert_eq!(ours.icon, theirs["icon"].as_str().unwrap(), "icon of {}", ours.id);
            assert_eq!(ours.keywords, theirs["keywords"].as_str().unwrap(), "keywords of {}", ours.id);
        }
    }

    #[test]
    fn ids_are_unique_and_every_section_is_listed() {
        let mut ids: Vec<&str> = TOOLS.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TOOLS.len());
        for t in TOOLS.iter() {
            assert!(SECTIONS.contains(&t.section), "unknown section {}", t.section);
        }
        for s in SECTIONS.iter() {
            assert!(tools_in_section(s).count() > 0, "empty section {s}");
        }
        assert_eq!(tool_by_id("dashboard").unwrap().title, "Dashboard");
        assert!(tool_by_id("nope").is_none());
    }
}
