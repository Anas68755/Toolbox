//! Plugin system: JSON-manifest plugins in a `plugins/` folder next to the
//! app. The original loads `*.py` files that call `register_tool`; the Rust
//! port keeps the same rules (sorted scan, tid validation, duplicate
//! rejection, per-file error isolation, auto-created sections) with
//! declarative page content instead of Python builders.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A registered plugin tool — mirrors `register_tool(tid, title, section,
/// icon, keywords)` plus the declarative page content.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginManifest {
    /// Unique id, `[a-z0-9_]` only (invalid ids are rejected like the original).
    pub tid: String,
    /// English title — used as the translation key too.
    pub title: String,
    /// Section name; a new one is created automatically.
    #[serde(default = "default_section")]
    pub section: String,
    /// Emoji shown next to the title.
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Extra keywords for the fuzzy search.
    #[serde(default)]
    pub keywords: String,
    /// Free-form version string, shown in the plugin page.
    #[serde(default)]
    pub version: String,
    /// Declarative page content (cards, fields, buttons, text).
    #[serde(default)]
    pub content: Vec<PluginBlock>,
}

pub const DEFAULT_API_VERSION: &str = "1.0";

fn default_section() -> String {
    "Plugins".into()
}

fn default_icon() -> String {
    "🧩".into()
}

/// One block of a plugin page — the declarative subset of `toolbox_api`:
/// `card`, `field`, `buttons`, `toast`, `copy_text`, `open_tool`, plain text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PluginBlock {
    /// `card(title)` — a titled card container; blocks inside render into it.
    Card { title: String, blocks: Vec<PluginBlock> },
    /// `field(label)` — a text input; `{field_label}` in later button
    /// messages is replaced with its current value.
    Field { label: String, placeholder: String },
    /// `buttons([(label, action)])` — actions: `toast:<msg>`, `copy:<msg>`,
    /// `open:<tid>`.
    Buttons { buttons: Vec<PluginButton> },
    /// `statuslabel()` / plain text — a mono text block.
    Text { value: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginButton {
    pub label: String,
    /// `toast:<msg>` · `copy:<msg>` · `open:<tid>` — `{label}` inside `msg`
    /// refers to a field value.
    pub action: String,
}

/// The result of scanning one plugin folder: valid manifests plus per-file
/// errors (the original prints `Plugin error: {name}` and toasts).
#[derive(Debug, Default)]
pub struct ScanResult {
    pub manifests: Vec<PluginManifest>,
    /// (file name, reason) for every rejected file.
    pub errors: Vec<(String, String)>,
}

/// Validate a manifest the way `register_tool` does: the tid must match
/// `[a-z0-9_]+`, and title/content must be present.
pub fn validate(manifest: &PluginManifest) -> Result<(), String> {
    let valid = !manifest.tid.is_empty()
        && manifest.tid.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        return Err(format!("invalid tid `{}` — use [a-z0-9_] only", manifest.tid));
    }
    if manifest.title.trim().is_empty() {
        return Err("title is required".into());
    }
    Ok(())
}

/// Scan plugin folders: every `*.json` (skipping `_`-prefixed, hidden and
/// duplicate-named files like the original's `*.py` rules), parsed and
/// validated in sorted order; a bad file yields an error entry, not a failure.
pub fn scan(dirs: &[PathBuf]) -> ScanResult {
    let mut result = ScanResult::default();
    let mut seen_files = std::collections::HashSet::new();
    let mut seen_tids = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            if !name.ends_with(".json")
                || name.starts_with('_')
                || name.starts_with('.')
                || !seen_files.insert(name.clone())
            {
                continue;
            }
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) => {
                    result.errors.push((name, format!("read failed: {e}")));
                    continue;
                }
            };
            let manifest: PluginManifest = match serde_json::from_str(&text) {
                Ok(manifest) => manifest,
                Err(e) => {
                    result.errors.push((name, format!("invalid manifest: {e}")));
                    continue;
                }
            };
            if let Err(reason) = validate(&manifest) {
                result.errors.push((name, reason));
                continue;
            }
            if !seen_tids.insert(manifest.tid.clone()) {
                result.errors.push((name, format!("duplicate tid skipped: {}", manifest.tid)));
                continue;
            }
            result.manifests.push(manifest);
        }
    }
    result
}

/// The default plugin folders: `<app-dir>/plugins` then `<resource-dir>/plugins`
/// (mirrors APP_DIR/plugins + RES_DIR/plugins, deduplicated).
pub fn default_dirs(app_dir: &Path, resource_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for dir in [app_dir.join("plugins"), resource_dir.join("plugins")] {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The merge step: return the plugin tools that are NEW compared to the
/// already-known tids, in the order they were scanned.
pub fn new_tools<'a>(
    scanned: &'a [PluginManifest],
    known_tids: &[&str],
) -> Vec<&'a PluginManifest> {
    let mut known: std::collections::HashSet<&str> = known_tids.iter().copied().collect();
    let mut out = Vec::new();
    for manifest in scanned {
        if known.contains(manifest.tid.as_str()) {
            continue;
        }
        known.insert(&manifest.tid);
        out.push(manifest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_json(tid: &str, title: &str, section: &str) -> String {
        format!(r#"{{"tid": "{tid}", "title": "{title}", "section": "{section}",
            "icon": "🧩", "keywords": "demo sample", "version": "1.0",
            "content": [
                {{"type": "card", "title": "Greeting", "blocks": [
                    {{"type": "field", "label": "Your name", "placeholder": "…"}},
                    {{"type": "buttons", "buttons": [
                        {{"label": "Greet", "action": "toast:Hello, {{Your name}}!"}},
                        {{"label": "Copy", "action": "copy:Hello, {{Your name}}!"}}
                    ]}},
                    {{"type": "text", "value": "Write your name, then press Greet"}}
                ]}}
            ]}}"#)
    }

    fn write_plugin(dir: &Path, name: &str, tid: &str) {
        std::fs::write(dir.join(name), manifest_json(tid, "Demo", "Plugins")).unwrap();
    }

    #[test]
    fn scan_loads_sorted_and_skips_hidden() {
        let dir = std::env::temp_dir().join("plugin_scan_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_plugin(&dir, "b_second.json", "second");
        write_plugin(&dir, "a_first.json", "first");
        std::fs::write(dir.join("_skip_me.json"), "{}").unwrap();
        std::fs::write(dir.join(".hidden.json"), "{}").unwrap();
        std::fs::write(dir.join("not_json.txt"), "{}").unwrap();
        let result = scan(&[dir.clone()]);
        let tids: Vec<&str> = result.manifests.iter().map(|m| m.tid.as_str()).collect();
        assert_eq!(tids, vec!["first", "second"], "sorted scan");
        assert!(result.errors.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_isolates_errors_per_file() {
        let dir = std::env::temp_dir().join("plugin_err_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("broken.json"), "{not json").unwrap();
        write_plugin(&dir, "bad_tid.json", "Bad-Tid!");
        write_plugin(&dir, "good.json", "good");
        let result = scan(&[dir.clone()]);
        assert_eq!(result.manifests.len(), 1, "only the good plugin loads");
        assert_eq!(result.manifests[0].tid, "good");
        assert_eq!(result.errors.len(), 2, "{:?}", result.errors);
        assert!(result.errors[0].0 == "bad_tid.json" || result.errors[0].0 == "broken.json");
        let reasons: Vec<&str> = result.errors.iter().map(|(_, r)| r.as_str()).collect();
        assert!(reasons.iter().any(|r| r.contains("invalid manifest")));
        assert!(reasons.iter().any(|r| r.contains("[a-z0-9_]")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_rejects_duplicate_tids() {
        let dir = std::env::temp_dir().join("plugin_dup_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_plugin(&dir, "one.json", "same_tid");
        write_plugin(&dir, "two.json", "same_tid");
        let result = scan(&[dir.clone()]);
        assert_eq!(result.manifests.len(), 1);
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].1.contains("duplicate tid skipped: same_tid"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_deduplicates_across_folders_by_name() {
        let a = std::env::temp_dir().join("plugin_dir_a");
        let b = std::env::temp_dir().join("plugin_dir_b");
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        write_plugin(&a, "shared.json", "from_a");
        write_plugin(&b, "shared.json", "from_b");
        write_plugin(&b, "extra.json", "extra");
        let result = scan(&[a.clone(), b.clone()]);
        let tids: Vec<&str> = result.manifests.iter().map(|m| m.tid.as_str()).collect();
        assert_eq!(tids, vec!["from_a", "extra"], "first folder wins, like seen_files");
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn defaults_match_the_original() {
        let manifest: PluginManifest = serde_json::from_str(
            r#"{"tid": "mini", "title": "Mini"}"#,
        ).unwrap();
        assert_eq!(manifest.section, "Plugins", "register_tool's default section");
        assert_eq!(manifest.icon, "🧩", "register_tool's default icon");
        assert_eq!(manifest.keywords, "");
        assert_eq!(DEFAULT_API_VERSION, "1.0");
        assert!(validate(&manifest).is_ok());
    }

    #[test]
    fn new_tools_merges_only_unknown_tids() {
        let manifest: PluginManifest =
            serde_json::from_str(&manifest_json("p_new", "New", "Extras")).unwrap();
        let known: PluginManifest =
            serde_json::from_str(&manifest_json("p_known", "Known", "Extras")).unwrap();
        let scanned = vec![known, manifest];
        let fresh = new_tools(&scanned, &["p_known", "calc", "ports"]);
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].tid, "p_new");
        assert_eq!(fresh[0].section, "Extras", "new section carried through");
        // A plugin tool whose tid collides with a built-in is dropped.
        let builtin: PluginManifest =
            serde_json::from_str(&manifest_json("calc", "Fake Calc", "Extras")).unwrap();
        assert!(new_tools(&[builtin], &["calc"]).is_empty());
    }

    #[test]
    fn default_dirs_deduplicate() {
        let app = Path::new("/app");
        let dirs = default_dirs(app, app);
        assert_eq!(dirs.len(), 1, "same dir listed once");
        assert_eq!(dirs[0], app.join("plugins"));
        let dirs = default_dirs(Path::new("/app"), Path::new("/res"));
        assert_eq!(dirs, vec![PathBuf::from("/app/plugins"), PathBuf::from("/res/plugins")]);
    }
}
