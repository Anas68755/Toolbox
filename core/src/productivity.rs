//! Productivity: todo tasks, notes and the backup bundle — same file formats
//! and reports as the original (tasks JSON, notes text, settings with API
//! keys blanked out of backups).

use std::path::{Path, PathBuf};

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::settings::Settings;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub text: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub created: String,
}

fn default_priority() -> String {
    "normal".into()
}

pub const PRIORITIES: [&str; 3] = ["low", "normal", "high"];

/// The todo list lives in `<data>/tasks.json` (the original's
/// `ultimate_toolbox_tasks.json`).
pub struct TasksStore {
    path: PathBuf,
}

impl TasksStore {
    pub fn new(data_dir: &Path) -> Self {
        Self { path: data_dir.join("ultimate_toolbox_tasks.json") }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load(&self) -> Vec<Task> {
        let Ok(raw) = std::fs::read(&self.path) else {
            return Vec::new();
        };
        serde_json::from_slice(&raw).unwrap_or_else(|_| Vec::new())
    }

    fn persist(&self, tasks: &[Task]) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(tasks).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    pub fn list(&self) -> Vec<Task> {
        self.load()
    }

    pub fn add(&self, text: &str, priority: &str) -> Result<Vec<Task>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("empty task".into());
        }
        if !PRIORITIES.contains(&priority) {
            return Err(format!("unknown priority: {priority}"));
        }
        let mut tasks = self.load();
        tasks.push(Task {
            text: text.to_string(),
            done: false,
            priority: priority.to_string(),
            created: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        });
        self.persist(&tasks)?;
        Ok(tasks)
    }

    pub fn toggle(&self, index: usize) -> Result<Vec<Task>, String> {
        let mut tasks = self.load();
        let task = tasks.get_mut(index).ok_or("no such task")?;
        task.done = !task.done;
        self.persist(&tasks)?;
        Ok(tasks)
    }

    pub fn remove(&self, index: usize) -> Result<Vec<Task>, String> {
        let mut tasks = self.load();
        if index >= tasks.len() {
            return Err("no such task".into());
        }
        tasks.remove(index);
        self.persist(&tasks)?;
        Ok(tasks)
    }

    pub fn clear_done(&self) -> Result<Vec<Task>, String> {
        let tasks: Vec<Task> = self.load().into_iter().filter(|t| !t.done).collect();
        self.persist(&tasks)?;
        Ok(tasks)
    }

    /// Replace the whole list (used by the backup import).
    pub fn replace(&self, tasks: &[Task]) -> Result<(), String> {
        self.persist(tasks)
    }

    /// `3/5 done` — the counter line under the list.
    pub fn counter(tasks: &[Task]) -> String {
        let done = tasks.iter().filter(|t| t.done).count();
        format!("{}/{} done", done, tasks.len())
    }
}

/// The notes scratchpad: one UTF-8 text file, saved atomically.
pub struct NotesStore {
    path: PathBuf,
}

impl NotesStore {
    pub fn new(data_dir: &Path) -> Self {
        Self { path: data_dir.join("ultimate_toolbox_notes.txt") }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap_or_default()
    }

    pub fn save(&self, text: &str) -> Result<String, String> {
        let trimmed = text.trim_end_matches('\n');
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("txt.tmp");
        std::fs::write(&tmp, trimmed).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
        Ok(format!("✓ Save {}", Local::now().format("%H:%M:%S")))
    }
}

/// One row of the "Local files" card.
#[derive(Debug, Serialize)]
pub struct BackupFileInfo {
    pub name: String,
    pub exists: bool,
    pub size: u64,
}

pub const BACKUP_APP: &str = "Ultimate Toolbox";

/// Export / import the backup bundle (`toolbox_backup.json`).
pub struct Backup {
    data_dir: PathBuf,
}

impl Backup {
    pub fn new(data_dir: &Path) -> Self {
        Self { data_dir: data_dir.to_path_buf() }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn bundle_path(&self, name: &str) -> PathBuf {
        self.data_dir.join("backups").join(name)
    }

    /// Export settings (API keys blanked), tasks, notes and history into one
    /// JSON bundle; returns the report the tool displays.
    pub fn export(&self, settings: &Settings, tasks: &[Task], notes: &str) -> Result<String, String> {
        std::fs::create_dir_all(self.data_dir.join("backups")).map_err(|e| e.to_string())?;
        let stamp = Local::now().format("%Y%m%d_%H%M%S");
        let path = self.bundle_path(&format!("toolbox_backup_{stamp}.json"));
        let mut safe_settings = settings.clone();
        let keys: Vec<String> = safe_settings.api_keys.keys().cloned().collect();
        for key in keys {
            safe_settings.api_keys.insert(key, String::new());
        }
        let bundle = serde_json::json!({
            "app": BACKUP_APP,
            "exported": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            "settings": safe_settings,
            "tasks": tasks,
            "notes": notes,
            "history": settings.recent,
        });
        let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(format!(
            "✓ exported → {}\n{}\nAPI keys are not included in backups.",
            path.display(),
            crate::util::human_size(size as f64),
        ))
    }

    /// Import a bundle: restore tasks and notes, merge non-empty API keys.
    pub fn import(
        &self,
        path: &str,
        settings: &mut Settings,
        tasks_store: &TasksStore,
        notes_store: &NotesStore,
    ) -> Result<String, String> {
        let raw = std::fs::read(path).map_err(|e| format!("cannot read backup: {e}"))?;
        let bundle: serde_json::Value =
            serde_json::from_slice(&raw).map_err(|e| format!("bad backup file: {e}"))?;
        if let Some(tasks_value) = bundle.get("tasks") {
            let tasks: Vec<Task> = serde_json::from_value(tasks_value.clone())
                .unwrap_or_else(|_| Vec::new());
            tasks_store.replace(&tasks)?;
        }
        let notes = bundle.get("notes").and_then(|n| n.as_str()).unwrap_or("");
        notes_store.save(notes)?;
        if let Some(incoming) = bundle.get("settings").and_then(|s| s.get("api_keys")) {
            if let Some(map) = incoming.as_object() {
                for (key, value) in map {
                    if let Some(value) = value.as_str().filter(|v| !v.trim().is_empty()) {
                        settings.api_keys.insert(key.clone(), value.to_string());
                    }
                }
            }
        }
        Ok(format!("✓ imported from {path}\nRestart the app to apply everything."))
    }

    /// The "Local files" card: name, existence and size per storage file.
    pub fn local_files(&self) -> Vec<BackupFileInfo> {
        [crate::settings::SETTINGS_FILE, "ultimate_toolbox_tasks.json", "ultimate_toolbox_notes.txt"]
            .iter()
            .map(|name| {
                let path = self.data_dir.join(name);
                match std::fs::metadata(&path) {
                    Ok(meta) => BackupFileInfo { name: name.to_string(), exists: true, size: meta.len() },
                    Err(_) => BackupFileInfo { name: name.to_string(), exists: false, size: 0 },
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Storage;

    fn temp_store() -> (tempfile::TempDir, TasksStore, NotesStore, Backup) {
        let dir = tempfile::tempdir().unwrap();
        let tasks = TasksStore::new(dir.path());
        let notes = NotesStore::new(dir.path());
        let backup = Backup::new(dir.path());
        (dir, tasks, notes, backup)
    }

    #[test]
    fn todo_crud_and_counter() {
        let (_dir, tasks, _notes, _backup) = temp_store();
        assert!(tasks.list().is_empty());
        assert!(tasks.add("   ", "normal").is_err(), "blank tasks rejected");
        assert!(tasks.add("write docs", "urgent").is_err(), "bad priority rejected");

        let list = tasks.add("write docs", "high").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].text, "write docs");
        assert_eq!(list[0].priority, "high");
        assert!(!list[0].done);
        assert_eq!(list[0].created.len(), 19, "ISO timestamp with seconds");

        tasks.add("ship it", "normal").unwrap();
        let list = tasks.toggle(0).unwrap();
        assert!(list[0].done);
        assert_eq!(TasksStore::counter(&list), "1/2 done");
        let list = tasks.toggle(0).unwrap();
        assert!(!list[0].done);

        let list = tasks.remove(1).unwrap();
        assert_eq!(list.len(), 1);
        assert!(tasks.remove(5).is_err());

        tasks.toggle(0).unwrap();
        let list = tasks.clear_done().unwrap();
        assert!(list.is_empty(), "done tasks cleared");
        assert!(!tasks.path().exists()
            || String::from_utf8_lossy(&std::fs::read(tasks.path()).unwrap()).contains("[]"));
    }

    #[test]
    fn todo_store_survives_restarts_and_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = TasksStore::new(dir.path());
        store.add("task one", "low").unwrap();
        store.add("task two", "normal").unwrap();
        let again = TasksStore::new(dir.path());
        assert_eq!(again.list().len(), 2, "persisted across instances");

        std::fs::write(store.path(), b"{broken").unwrap();
        assert!(TasksStore::new(dir.path()).list().is_empty(), "bad file → empty list");
    }

    #[test]
    fn notes_round_trip_trims_trailing_newlines() {
        let (_dir, _tasks, notes, _backup) = temp_store();
        assert_eq!(notes.load(), "");
        let stamp = notes.save("hello\nworld\n\n").unwrap();
        assert!(stamp.starts_with("✓ Save "), "{stamp}");
        assert_eq!(notes.load(), "hello\nworld", "trailing newlines trimmed");
    }

    #[test]
    fn backup_export_blanks_api_keys_and_import_restores() {
        let (_dir, tasks, notes, backup) = temp_store();
        let mut settings = Settings::default();
        settings.api_keys.insert("openai".into(), "sk-secret".into());
        settings.api_keys.insert("newsapi".into(), "key-2".into());
        settings.recent.push("counter".into());

        tasks.add("persisted task", "normal").unwrap();
        notes.save("my notes").unwrap();

        let report = backup.export(&settings, &tasks.list(), &notes.load()).unwrap();
        assert!(report.contains("toolbox_backup_"), "{report}");
        assert!(report.contains("API keys are not included in backups."));

        // Inspect the written bundle.
        let mut found = None;
        for entry in std::fs::read_dir(backup.data_dir().join("backups")).unwrap() {
            found = Some(entry.unwrap().path());
        }
        let path = found.unwrap();
        let bundle: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(bundle["app"], BACKUP_APP);
        assert_eq!(bundle["settings"]["api_keys"]["openai"], "", "api keys blanked");
        assert_eq!(bundle["notes"], "my notes");
        assert_eq!(bundle["tasks"][0]["text"], "persisted task");
        assert_eq!(bundle["history"][0], "counter");

        // Import into a fresh store with different keys.
        let (_dir2, tasks2, notes2, _b2) = temp_store();
        let mut settings2 = Settings::default();
        settings2.api_keys.insert("openai".into(), "old-value".into());
        settings2.api_keys.insert("currencyapi".into(), "keep-me".into());
        let report = backup
            .import(path.to_str().unwrap(), &mut settings2, &tasks2, &notes2)
            .unwrap();
        assert!(report.contains("Restart the app to apply everything."), "{report}");
        assert_eq!(tasks2.list()[0].text, "persisted task");
        assert_eq!(notes2.load(), "my notes");
        assert_eq!(settings2.api_keys.get("openai").unwrap(), "old-value", "blank keys never overwrite");
        assert_eq!(settings2.api_keys.get("currencyapi").unwrap(), "keep-me", "untouched key kept");
        assert_eq!(settings2.api_keys.get("newsapi").unwrap(), "", "blank keys are never imported");
    }

    #[test]
    fn backup_import_rejects_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.json");
        std::fs::write(&broken, b"not json{").unwrap();
        let (_d, tasks, notes, backup) = temp_store();
        let mut settings = Settings::default();
        assert!(backup
            .import(broken.to_str().unwrap(), &mut settings, &tasks, &notes)
            .is_err());
        assert!(backup.import("/no/such.json", &mut settings, &tasks, &notes).is_err());
    }

    #[test]
    fn backup_lists_local_files() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path());
        let backup = Backup::new(storage.data_dir());
        let files = backup.local_files();
        assert_eq!(files.len(), 3);
        assert!(files.iter().all(|f| !f.exists), "nothing created yet");
        storage.save_settings(&Settings::default()).unwrap();
        let files = backup.local_files();
        assert!(files[0].name == crate::settings::SETTINGS_FILE && files[0].exists, "settings created");
        assert!(!files.iter().any(|f| f.name == "ultimate_toolbox_tasks.json" && f.exists));
        // After the first save the file shows up.
        TasksStore::new(storage.data_dir()).add("x", "low").unwrap();
        let files = backup.local_files();
        assert!(files.iter().any(|f| f.name == "ultimate_toolbox_tasks.json" && f.exists));
    }
}
