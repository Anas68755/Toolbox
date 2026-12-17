//! User settings.
//!
//! The file is schema-compatible with the Python version's
//! `ultimate_toolbox_settings.json`: known keys are typed, keys written by
//! other versions (LLM parameters, agent mode, ...) are kept untouched, so a
//! round trip never loses data. Saving is atomic (temp file + rename) and on
//! Unix the file is readable by its owner only, because it holds API keys.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tempfile::Builder;

use crate::registry::{SECTIONS, tool_by_id};

pub const LANGS: [&str; 10] = ["en", "ar", "zh", "hi", "es", "fr", "bn", "pt", "ru", "ur"];
pub const APPEARANCES: [&str; 2] = ["Dark", "Light"];
pub const FONT_SIZES: [&str; 4] = ["Small", "Normal", "Large", "Extra large"];
/// Number of recently used tools remembered in the sidebar.
pub const MAX_RECENT: usize = 8;
pub const SETTINGS_FILE: &str = "ultimate_toolbox_settings.json";

const FIELD_NAMES: [&str; 9] = [
    "lang", "appearance", "font_size", "favorites", "recent", "collapsed",
    "polybuild_path", "api_keys", "presets",
];
/// Settings that are dictionaries; a patch merges them instead of replacing them.
const MAP_FIELDS: [&str; 2] = ["api_keys", "presets"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: String,
    pub appearance: String,
    pub font_size: String,
    pub favorites: Vec<String>,
    /// Most recently used tool first.
    pub recent: Vec<String>,
    /// Sections collapsed in the sidebar.
    pub collapsed: Vec<String>,
    pub polybuild_path: String,
    pub api_keys: BTreeMap<String, String>,
    pub presets: BTreeMap<String, Value>,
    /// Keys this build does not interpret; preserved so nothing is lost.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        let api_keys = [
            ("openweather", ""), ("newsapi", ""), ("ipinfo", ""), ("github", ""),
            ("openai", ""), ("openai_base", "https://api.openai.com/v1"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        Self {
            lang: "en".into(),
            appearance: "Dark".into(),
            font_size: "Normal".into(),
            favorites: Vec::new(),
            recent: Vec::new(),
            collapsed: Vec::new(),
            polybuild_path: String::new(),
            api_keys,
            presets: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Replace impossible values with defaults and drop references to tools
    /// that no longer exist, so a hand-edited or older file cannot break the UI.
    pub fn sanitize(&mut self) {
        if !LANGS.contains(&self.lang.as_str()) {
            self.lang = "en".into();
        }
        if !APPEARANCES.contains(&self.appearance.as_str()) {
            self.appearance = "Dark".into();
        }
        if !FONT_SIZES.contains(&self.font_size.as_str()) {
            self.font_size = "Normal".into();
        }
        self.favorites = known_tools(&self.favorites);
        self.recent = known_tools(&self.recent);
        self.recent.truncate(MAX_RECENT);
        self.collapsed = self.collapsed.iter().filter(|s| SECTIONS.contains(&s.as_str()))
            .fold(Vec::new(), |mut acc, s| {
                if !acc.contains(s) { acc.push(s.clone()); }
                acc
            });
    }

    /// Merge a partial settings object (`{"lang": "ar"}`) into this one.
    pub fn apply_patch(&mut self, patch: &Value) -> Result<(), String> {
        let Some(changes) = patch.as_object() else {
            return Err("Settings patch must be a JSON object".into());
        };
        let mut merged = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let map = merged.as_object_mut().ok_or("Settings are not a JSON object")?;
        for (key, value) in changes {
            // Map-shaped settings are merged key by key; a null value removes one entry.
            if MAP_FIELDS.contains(&key.as_str()) {
                if let (Some(target), Some(incoming)) =
                    (map.get_mut(key).and_then(Value::as_object_mut), value.as_object())
                {
                    for (name, item) in incoming {
                        if item.is_null() {
                            target.remove(name);
                        } else {
                            target.insert(name.clone(), item.clone());
                        }
                    }
                    continue;
                }
            }
            map.insert(key.clone(), value.clone());
        }
        match serde_json::from_value::<Settings>(merged) {
            Ok(mut settings) => {
                settings.sanitize();
                *self = settings;
                Ok(())
            }
            Err(_) => {
                // Report which key is wrong; the combined error would not name it.
                let bad = changes.iter().find(|(key, value)| {
                    FIELD_NAMES.contains(&key.as_str())
                        && serde_json::from_value::<Settings>(json!({ key.as_str(): value })).is_err()
                });
                match bad {
                    Some((key, _)) => Err(format!("Invalid value for setting \"{key}\"")),
                    None => Err("Invalid settings".into()),
                }
            }
        }
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.favorites.iter().any(|f| f == id)
    }

    pub fn toggle_favorite(&mut self, id: &str) {
        match self.favorites.iter().position(|f| f == id) {
            Some(i) => {
                self.favorites.remove(i);
            }
            None => {
                if tool_by_id(id).is_some() {
                    self.favorites.push(id.to_string());
                }
            }
        }
    }

    /// Put a tool at the front of the recent list.
    pub fn touch_recent(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(MAX_RECENT);
    }
}

fn known_tools(ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids.iter().filter(|id| tool_by_id(id).is_some()) {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

/// The folder holding all local files of the app.
#[derive(Debug, Clone)]
pub struct Storage {
    data_dir: PathBuf,
}

impl Storage {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self { data_dir: data_dir.into() }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join(SETTINGS_FILE)
    }

    /// Load the settings; a missing or damaged file yields the defaults.
    /// A damaged file is renamed to `*.broken-<timestamp>` instead of being
    /// silently overwritten by the next save.
    pub fn load_settings(&self) -> Settings {
        let path = self.settings_path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Settings::default();
        };
        match serde_json::from_str::<Settings>(&text) {
            Ok(mut settings) => {
                settings.sanitize();
                settings
            }
            Err(_) => {
                let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let _ = fs::rename(&path, path.with_extension(format!("json.broken-{stamp}")));
                Settings::default()
            }
        }
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        write_json_atomically(&self.settings_path(), settings)
    }
}

/// Write `value` as pretty JSON to `path` without ever leaving a half-written
/// file behind: the text goes to a temp file in the same folder, is flushed to
/// disk, and then replaces the target with a single rename.
pub fn write_json_atomically<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let dir = path.parent().ok_or_else(|| format!("No folder for {}", path.display()))?;
    fs::create_dir_all(dir).map_err(|e| format!("Cannot create data folder {}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let mut file = Builder::new().prefix(".tmp-").tempfile_in(dir)
        .map_err(|e| format!("Cannot write to {}: {e}", dir.display()))?;
    use std::io::Write;
    file.write_all(text.as_bytes()).and_then(|()| file.as_file().sync_all())
        .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file().set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("Cannot protect {}: {e}", path.display()))?;
    }
    file.persist(path).map_err(|e| format!("Cannot save {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage() -> (tempfile::TempDir, Storage) {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path());
        (dir, storage)
    }

    #[test]
    fn defaults_match_the_python_app() {
        let s = Settings::default();
        assert_eq!(s.lang, "en");
        assert_eq!(s.appearance, "Dark");
        assert_eq!(s.font_size, "Normal");
        assert_eq!(s.api_keys["openai_base"], "https://api.openai.com/v1");
        assert!(s.favorites.is_empty() && s.recent.is_empty());
    }

    #[test]
    fn partial_file_is_completed_with_defaults() {
        let (_dir, storage) = storage();
        fs::write(storage.settings_path(), r#"{"lang":"ar","favorites":["calc","nope","calc"],
            "collapsed":["Files","Ghosts","Files"],"llm_params":{"n":42}}"#).unwrap();
        let s = storage.load_settings();
        assert_eq!(s.lang, "ar");
        assert_eq!(s.appearance, "Dark", "missing keys fall back to defaults");
        assert_eq!(s.favorites, vec!["calc".to_string()], "unknown ids and duplicates are dropped");
        assert_eq!(s.collapsed, vec!["Files".to_string()]);
        assert_eq!(s.extra["llm_params"]["n"], 42, "unknown keys survive loading");
    }

    #[test]
    fn damaged_file_is_kept_aside_and_defaults_are_used() {
        let (dir, storage) = storage();
        fs::write(storage.settings_path(), "{ not json").unwrap();
        let s = storage.load_settings();
        assert_eq!(s, Settings::default());
        assert!(!storage.settings_path().exists());
        let kept: Vec<_> = fs::read_dir(dir.path()).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("ultimate_toolbox_settings.json.broken-"))
            .collect();
        assert_eq!(kept.len(), 1, "the damaged file is renamed, not deleted");

        fs::write(storage.settings_path(), "[]").unwrap();
        assert_eq!(storage.load_settings(), Settings::default(), "valid JSON of the wrong shape");
    }

    #[test]
    fn missing_file_means_defaults() {
        let (_dir, storage) = storage();
        assert_eq!(storage.load_settings(), Settings::default());
    }

    #[test]
    fn round_trip_keeps_everything() {
        let (_dir, storage) = storage();
        let mut s = Settings::default();
        s.apply_patch(&json!({
            "lang": "ur", "appearance": "Light", "font_size": "Large",
            "favorites": ["calc", "qr"], "recent": ["calc", "notes"],
            "api_keys": {"github": "ghp_test"}, "presets": {"p1": {"a": 1}},
            "llm_recent": ["model.gguf"]
        }))
        .unwrap();
        storage.save_settings(&s).unwrap();
        let loaded = storage.load_settings();
        assert_eq!(loaded, s);
        assert_eq!(loaded.api_keys["openai_base"], "https://api.openai.com/v1",
            "patching one API key keeps the others");

        s.apply_patch(&json!({"api_keys": {"github": null, "newsapi": "key"}})).unwrap();
        assert!(!s.api_keys.contains_key("github"), "null removes a single entry");
        assert_eq!(s.api_keys["newsapi"], "key");
        assert_eq!(s.api_keys["openai_base"], "https://api.openai.com/v1");
    }

    #[test]
    fn save_is_atomic_and_leaves_no_temp_files() {
        let (dir, storage) = storage();
        storage.save_settings(&Settings::default()).unwrap();
        storage.save_settings(&Settings::default()).unwrap();
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from(SETTINGS_FILE)]);
        let text = fs::read_to_string(storage.settings_path()).unwrap();
        assert!(text.starts_with('{') && text.ends_with('\n') == false);
    }

    #[cfg(unix)]
    #[test]
    fn saved_file_is_readable_by_the_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, storage) = storage();
        storage.save_settings(&Settings::default()).unwrap();
        let mode = fs::metadata(storage.settings_path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn patch_rejects_wrong_types_and_names_the_key() {
        let mut s = Settings::default();
        let err = s.apply_patch(&json!({"lang": "de", "favorites": 5})).unwrap_err();
        assert!(err.contains("favorites"), "{err}");
        assert_eq!(s, Settings::default(), "a rejected patch changes nothing");
        assert!(s.apply_patch(&json!("not an object")).is_err());
    }

    #[test]
    // Impossible values are replaced, not rejected.
    fn patch_sanitizes_values() {
        let mut s = Settings::default();
        s.apply_patch(&json!({"lang": "xx", "appearance": "Neon", "font_size": "Huge",
            "favorites": ["ghost"], "recent": ["calc", "calc", "notes"]})).unwrap();
        assert_eq!(s.lang, "en");
        assert_eq!(s.appearance, "Dark");
        assert_eq!(s.font_size, "Normal");
        assert!(s.favorites.is_empty());
        assert_eq!(s.recent, vec!["calc".to_string(), "notes".to_string()]);
    }

    #[test]
    fn favorites_toggle_and_recent_list() {
        let mut s = Settings::default();
        s.toggle_favorite("calc");
        s.toggle_favorite("ghost");
        assert_eq!(s.favorites, vec!["calc".to_string()]);
        assert!(s.is_favorite("calc"));
        s.toggle_favorite("calc");
        assert!(!s.is_favorite("calc"));

        for id in ["calc", "qr", "notes", "calc"] {
            s.touch_recent(id);
        }
        assert_eq!(s.recent, vec!["calc", "notes", "qr"], "most recently used first");
        for i in 0..20 {
            s.touch_recent(registry_ids()[i % registry_ids().len()]);
        }
        assert!(s.recent.len() <= MAX_RECENT);
        assert_eq!(s.recent[0], registry_ids()[19 % registry_ids().len()]);
    }

    fn registry_ids() -> Vec<&'static str> {
        crate::registry::tools().iter().map(|t| t.id).collect()
    }
}
