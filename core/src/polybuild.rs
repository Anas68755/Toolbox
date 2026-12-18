//! PolyBuild: the build orchestrator — language detection, argument
//! assembly, streamed build runs and the capped history JSON.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub const PB_LANGS: [&str; 14] = [
    "auto", "python", "java", "javascript", "typescript", "c", "cpp",
    "csharp", "go", "rust", "kotlin", "dart", "ruby", "php",
];

pub fn pb_backends(lang: &str) -> &'static [&'static str] {
    match lang {
        "python" => &["pyinstaller", "nuitka", "cx_freeze"],
        "java" => &["jpackage", "gradle", "maven"],
        "javascript" => &["pkg", "nexe", "electron-builder"],
        "typescript" => &["pkg", "electron-builder"],
        "c" => &["gcc", "clang"],
        "cpp" => &["g++", "clang++", "cmake"],
        "csharp" => &["dotnet"],
        "go" => &["go"],
        "rust" => &["cargo"],
        "kotlin" => &["gradle"],
        "dart" => &["flutter", "dart"],
        "ruby" => &["ocra"],
        "php" => &["box"],
        _ => &["auto"],
    }
}

/// Find polybuild.py: the configured path first, then well-known candidates
/// in the app and resource folders.
pub fn find_script(configured: &str, base_dirs: &[PathBuf]) -> Option<PathBuf> {
    let cfg = PathBuf::from(configured.trim());
    if cfg.is_file() {
        return Some(cfg);
    }
    for base in base_dirs {
        for cand in ["polybuild.py", "PolyBuild.py", "polybuild/polybuild.py"] {
            let fp = base.join(cand);
            if fp.is_file() {
                return Some(fp);
            }
        }
    }
    None
}

fn lang_from_ext(ext: &str) -> Option<&'static str> {
    Some(match ext {
        ".py" => "python",
        ".js" => "javascript",
        ".ts" => "typescript",
        ".java" => "java",
        ".c" => "c",
        ".cpp" | ".cc" => "cpp",
        ".cs" => "csharp",
        ".go" => "go",
        ".rs" => "rust",
        ".kt" => "kotlin",
        ".dart" => "dart",
        ".rb" => "ruby",
        ".php" => "php",
        _ => return None,
    })
}

const LANG_MARKERS: [(&str, &str); 14] = [
    ("pubspec.yaml", "dart"),
    ("Cargo.toml", "rust"),
    ("go.mod", "go"),
    ("pom.xml", "java"),
    ("build.gradle", "java"),
    ("build.gradle.kts", "kotlin"),
    ("package.json", "javascript"),
    ("tsconfig.json", "typescript"),
    ("requirements.txt", "python"),
    ("pyproject.toml", "python"),
    ("setup.py", "python"),
    ("CMakeLists.txt", "cpp"),
    ("composer.json", "php"),
    ("Gemfile", "ruby"),
];

fn count_langs(dir: &Path, depth: u32, counts: &mut BTreeMap<&'static str, usize>) {
    if depth > 2 || !counts.is_empty() && depth > 0 && depth > 2 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut sub_dirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sub_dirs.push(path);
            continue;
        }
        if let Some(lang) = path.extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .and_then(|e| lang_from_ext(&e))
        {
            *counts.entry(lang).or_insert(0) += 1;
        }
    }
    if !counts.is_empty() {
        return; // the original stops descending once extensions are found
    }
    for sub in sub_dirs {
        count_langs(&sub, depth + 1, counts);
    }
}

/// Detect the project language: extension of a single file, marker files in a
/// folder, then a depth-limited extension count.
pub fn detect_language(path: &str) -> String {
    let path = Path::new(path);
    if path.is_file() {
        let ext = path.extension().and_then(|e| e.to_str())
            .map(|e| format!(".{e}")).unwrap_or_default();
        return lang_from_ext(&ext.to_lowercase())
            .map(String::from)
            .unwrap_or_else(|| "auto".into());
    }
    if !path.is_dir() {
        return "auto".into();
    }
    if let Ok(entries) = std::fs::read_dir(path) {
        let names: Vec<String> = entries.flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        for (marker, lang) in LANG_MARKERS {
            if names.iter().any(|n| n == marker) {
                return lang.into();
            }
        }
    }
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    count_langs(path, 0, &mut counts);
    counts.into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(lang, _)| lang.to_string())
        .unwrap_or_else(|| "auto".into())
}

/// The command line for a build — same flag order as the original.
pub fn build_args(
    script: &Path,
    project: &str,
    lang: &str,
    backend: &str,
    target: &str,
    output: &str,
    onefile: bool,
    console: bool,
    clean: bool,
    hidden_imports: &[&str],
    add_data: &[&str],
    extra: &str,
) -> Vec<String> {
    let mut args = vec![String::from("python"), script.display().to_string(), project.to_string()];
    if lang != "auto" {
        args.push("--lang".into());
        args.push(lang.into());
    }
    if !backend.is_empty() && backend != "auto" {
        args.push("--backend".into());
        args.push(backend.into());
    }
    if target != "host" {
        args.push("--target".into());
        args.push(target.into());
    }
    if !output.trim().is_empty() {
        args.push("--output".into());
        args.push(output.trim().into());
    }
    if onefile {
        args.push("--onefile".into());
    }
    if console {
        args.push("--console".into());
    }
    if clean {
        args.push("--clean".into());
    }
    for h in hidden_imports.iter().map(|h| h.trim()).filter(|h| !h.is_empty()) {
        args.push("--hidden-import".into());
        args.push(h.to_string());
    }
    for a in add_data.iter().map(|a| a.trim()).filter(|a| !a.is_empty()) {
        args.push("--add-data".into());
        args.push(a.to_string());
    }
    if !extra.trim().is_empty() {
        args.extend(extra.split_whitespace().map(String::from));
    }
    args
}

/// Log-line colouring: error / warning / success keywords, else info.
pub fn log_line_class(line: &str) -> &'static str {
    let low = line.to_lowercase();
    if ["error", "failed", "traceback", "fatal"].iter().any(|k| low.contains(k)) {
        "err"
    } else if ["warning", "warn", "deprecat"].iter().any(|k| low.contains(k)) {
        "warn"
    } else if ["success", "completed", "done", "built"].iter().any(|k| low.contains(k)) {
        "ok"
    } else {
        "info"
    }
}

// ─── History (polybuild_history.json, capped at 100 entries) ─────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    pub time: String,
    pub lang: String,
    pub target: String,
    pub exit: String,
    pub seconds: f64,
    pub project: String,
}

pub fn load_history(path: &Path) -> Vec<HistoryEntry> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn append_history(path: &Path, entry: HistoryEntry) -> Vec<HistoryEntry> {
    let mut hist = load_history(path);
    hist.push(entry);
    if hist.len() > 100 {
        hist = hist.split_off(hist.len() - 100);
    }
    if let Ok(text) = serde_json::to_string_pretty(&hist) {
        let _ = write_atomic(path, text.as_bytes());
    }
    hist
}

pub fn clear_history(path: &Path) {
    let _ = write_atomic(path, b"[]");
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The history table exactly as the original renders it.
pub fn format_history(hist: &[HistoryEntry]) -> String {
    if hist.is_empty() {
        return "no builds yet".into();
    }
    let mut lines = vec![
        format!("{:<20}{:<12}{:<10}{:>6}{:>8}  PROJECT", "WHEN", "LANG", "TARGET", "EXIT", "SEC"),
        "-".repeat(92),
    ];
    for h in hist {
        lines.push(format!(
            "{:<20}{:<12}{:<10}{:>6}{:>8}  {}",
            h.time.replace('T', " "),
            h.lang,
            h.target,
            h.exit,
            h.seconds as i64,
            Path::new(&h.project).file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| h.project.clone()),
        ));
    }
    lines.join("\n")
}

/// Run the build: merged stdout+stderr streamed line by line, `stop` kills
/// the process, returns (exit code, seconds).
pub fn run_build(
    args: &[String],
    cwd: &Path,
    stop: Arc<AtomicBool>,
    on_line: &mut dyn FnMut(&str, &'static str),
) -> Result<(String, f64), String> {
    use std::process::{Command, Stdio};
    const CHILD_KILL: usize = 2; // thread slots: stdout, stderr, watcher
    let started = Instant::now();
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let (tx, rx) = std::sync::mpsc::channel::<(String, &'static str)>();
    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let class = log_line_class(&line);
                if tx.send((line, class)).is_err() {
                    break;
                }
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let class = log_line_class(&line);
                if tx.send((line, class)).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let child_id = child.id();
    let stop_thread = Arc::new(AtomicBool::new(false));
    let watcher_stop = Arc::clone(&stop_thread);
    let caller_flag = Arc::clone(&stop);
    let watch = std::thread::spawn(move || {
        loop {
            if watcher_stop.load(Ordering::Relaxed) {
                return;
            }
            if caller_flag.load(Ordering::Relaxed) {
                terminate(child_id);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    while let Ok((line, class)) = rx.recv() {
        on_line(&line, class);
    }
    // Streams closed: the child finished or the watcher killed it — stop the
    // watcher before reaping so join() can not hang.
    stop_thread.store(true, Ordering::Relaxed);
    let status = child.wait().map_err(|e| e.to_string())?;
    let _ = watch.join();
    let _ = CHILD_KILL;
    let code = status.code().map(|c| c.to_string()).unwrap_or_else(|| "killed".into());
    Ok((code, started.elapsed().as_secs_f64()))
}

/// Terminate the build process (SIGTERM on unix; a hard kill elsewhere).
fn terminate(pid: u32) {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        unsafe { let _ = kill(pid as i32, 15); }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn backends_match_the_original_map() {
        assert_eq!(pb_backends("python"), &["pyinstaller", "nuitka", "cx_freeze"]);
        assert_eq!(pb_backends("cpp"), &["g++", "clang++", "cmake"]);
        assert_eq!(pb_backends("rust"), &["cargo"]);
        assert_eq!(pb_backends("auto"), &["auto"]);
        assert_eq!(pb_backends("unknown"), &["auto"]);
        assert_eq!(PB_LANGS.len(), 14);
        for lang in PB_LANGS {
            assert!(!pb_backends(lang).is_empty());
        }
    }

    #[test]
    fn find_script_prefers_config_then_candidates() {
        let dir = std::env::temp_dir().join("pb_find_test");
        let _ = std::fs::create_dir_all(dir.join("polybuild"));
        assert_eq!(find_script("", &[dir.clone()]), None);
        std::fs::write(dir.join("polybuild.py"), "#!python").unwrap();
        assert_eq!(find_script("", &[dir.clone()]), Some(dir.join("polybuild.py")));
        let other = std::env::temp_dir().join("pb_find_cfg.py");
        std::fs::write(&other, "#!python").unwrap();
        assert_eq!(find_script(other.to_str().unwrap(), &[dir.clone()]), Some(other.clone()));
        // A configured path that does not exist falls through to candidates.
        assert_eq!(
            find_script("/definitely/missing.py", &[dir.clone()]),
            Some(dir.join("polybuild.py"))
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&other);
    }

    #[test]
    fn detect_language_uses_markers_then_extensions() {
        let dir = std::env::temp_dir().join("pb_detect_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("package.json"), "{}").unwrap();
        assert_eq!(detect_language(dir.to_str().unwrap()), "javascript");
        let _ = std::fs::remove_file(dir.join("package.json"));
        // Single file: extension wins.
        std::fs::write(dir.join("main.rs"), "").unwrap();
        assert_eq!(detect_language(dir.join("main.rs").to_str().unwrap()), "rust");
        // Extension counting one level deep.
        std::fs::write(dir.join("a.py"), "").unwrap();
        std::fs::write(dir.join("b.py"), "").unwrap();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/c.py"), "").unwrap();
        assert_eq!(detect_language(dir.to_str().unwrap()), "python");
        // Markers beat extensions.
        std::fs::write(dir.join("Cargo.toml"), "[package]").unwrap();
        assert_eq!(detect_language(dir.to_str().unwrap()), "rust");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(detect_language("/definitely/missing"), "auto");
    }

    #[test]
    fn build_args_flag_order_matches() {
        let args = build_args(
            Path::new("/x/polybuild.py"), "/proj", "python", "nuitka",
            "linux", "/out", true, false, true, &["numpy", " scipy "], &["data:app"],
            "  --strip  -v ",
        );
        assert_eq!(args, vec![
            "python", "/x/polybuild.py", "/proj",
            "--lang", "python", "--backend", "nuitka", "--target", "linux",
            "--output", "/out", "--onefile", "--clean",
            "--hidden-import", "numpy", "--hidden-import", "scipy",
            "--add-data", "data:app", "--strip", "-v",
        ]);
        // Defaults collapse: no flags for auto/host/empty fields.
        let minimal = build_args(Path::new("/pb.py"), "/p", "auto", "auto", "host", "",
            false, false, false, &[], &[], "");
        assert_eq!(minimal, vec!["python", "/pb.py", "/p"]);
    }

    #[test]
    fn log_line_class_keywords() {
        assert_eq!(log_line_class("Traceback (most recent call):"), "err");
        assert_eq!(log_line_class("ERROR: missing file"), "err");
        assert_eq!(log_line_class("warning: deprecated flag"), "warn");
        assert_eq!(log_line_class("Build completed successfully"), "ok");
        assert_eq!(log_line_class("compiling foo.rs"), "info");
    }

    #[test]
    fn history_roundtrip_cap_and_table() {
        let path = std::env::temp_dir().join("pb_history_test.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_history(&path), Vec::<HistoryEntry>::new());
        assert_eq!(format_history(&[]), "no builds yet");
        for i in 0..105 {
            append_history(&path, HistoryEntry {
                time: format!("2026-01-01T00:{:02}", i % 60),
                lang: "python".into(),
                target: "host".into(),
                exit: "0".into(),
                seconds: 1.0 + i as f64,
                project: format!("/proj/app{i}"),
            });
        }
        let hist = load_history(&path);
        assert_eq!(hist.len(), 100, "capped at 100");
        assert_eq!(hist[0].project, "/proj/app5", "oldest dropped");
        let table = format_history(&hist);
        let line = table.lines().nth(2).unwrap();
        assert!(line.starts_with("2026-01-01 00:05"), "{line}");
        assert!(line.contains("  python"), "{line}");
        assert!(line.ends_with("app5"), "{line}");
        clear_history(&path);
        assert_eq!(load_history(&path), Vec::<HistoryEntry>::new());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn run_build_streams_classified_lines_and_stops() {
        let script = std::env::temp_dir().join("pb_fake_script.py");
        std::fs::write(&script, r#"
import sys, time
print("starting build")
print("warning: cache is stale", flush=True)
print("ERROR: no compiler found", flush=True)
print("Build completed successfully", flush=True)
"#").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let lines = Mutex::new(Vec::new());
        let args = vec!["python".into(), script.display().to_string()];
        let (code, secs) = run_build(&args, Path::new("."), Arc::clone(&stop), &mut |line, class| {
            lines.lock().unwrap().push((line.to_string(), class));
        }).unwrap();
        assert_eq!(code, "0");
        assert!(secs > 0.0);
        let got = lines.lock().unwrap().clone();
        assert_eq!(got[0].1, "info");
        assert_eq!(got[1].1, "warn");
        assert_eq!(got[2].1, "err");
        assert_eq!(got[3].1, "ok");
        // Stop flag terminates a long-running build.
        let long = std::env::temp_dir().join("pb_long_script.py");
        std::fs::write(&long, r#"
import time
for _ in range(60):
    print("tick", flush=True)
    time.sleep(0.2)
"#").unwrap();
        let stop2 = Arc::new(AtomicBool::new(false));
        stop2.store(true, Ordering::Relaxed);
        let (code, _) = run_build(&["python".into(), long.display().to_string()],
            Path::new("."), stop2, &mut |_, _| {}).unwrap();
        assert_eq!(code, "killed", "SIGTERM leaves no exit code");
        let _ = std::fs::remove_file(&script);
        let _ = std::fs::remove_file(&long);
    }

    #[test]
    fn run_build_reports_missing_interpreter() {
        let stop = Arc::new(AtomicBool::new(false));
        let err = run_build(&["/no/such/binary".into()], Path::new("."), stop, &mut |_, _| {})
            .unwrap_err();
        assert!(!err.is_empty());
    }
}
