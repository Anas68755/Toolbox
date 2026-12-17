//! Files tools: organizer, duplicate finder, bulk rename, split & merge,
//! checksum, ZIP tools, Base64 file and CSV ⇄ JSON.
//!
//! Same behavior as the original Python tools, including their safety rules:
//! dry-run previews, target-exists checks, zip-slip protection and the
//! three-stage duplicate detection (size → 8 KB prefix → full hash).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::Serialize;

use crate::util::{human_size, py_backrefs_to_rust, title_case, HashAlgo};

/// The original app's category map for the File Organizer.
pub const ORGANIZER_MAP: [(&str, &[&str]); 8] = [
    ("Images", &[".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".svg", ".tiff", ".heic"]),
    ("Videos", &[".mp4", ".mkv", ".avi", ".mov", ".wmv", ".flv", ".webm", ".m4v"]),
    ("Audio", &[".mp3", ".wav", ".flac", ".aac", ".ogg", ".m4a", ".wma"]),
    ("Documents", &[".pdf", ".doc", ".docx", ".txt", ".odt", ".rtf", ".md", ".xls",
        ".xlsx", ".ppt", ".pptx", ".csv"]),
    ("Archives", &[".zip", ".rar", ".7z", ".tar", ".gz", ".bz2", ".xz"]),
    ("Code", &[".py", ".js", ".ts", ".java", ".c", ".cpp", ".cs", ".go", ".rs",
        ".rb", ".php", ".html", ".css", ".json", ".xml", ".sh", ".kt"]),
    ("Executables", &[".exe", ".msi", ".apk", ".deb", ".rpm", ".dmg", ".appimage"]),
    ("Fonts", &[".ttf", ".otf", ".woff", ".woff2"]),
];

pub fn category_of(ext: &str) -> &'static str {
    // Extensions are compared with their dot, whether or not the caller passed one.
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let ext = format!(".{ext}");
    ORGANIZER_MAP
        .iter()
        .find(|(_, list)| list.contains(&ext.as_str()))
        .map(|(cat, _)| *cat)
        .unwrap_or("Other")
}

fn check_dir(path: &str) -> Result<PathBuf, String> {
    let dir = PathBuf::from(path);
    if !dir.is_dir() {
        return Err(format!("folder not found: {path}"));
    }
    Ok(dir)
}

fn check_file(path: &str) -> Result<PathBuf, String> {
    let file = PathBuf::from(path);
    if !file.is_file() {
        return Err(format!("file not found: {path}"));
    }
    Ok(file)
}

fn now_stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Group files by category and move them into `<folder>/<Category>/`.
/// With `dry_run` nothing is moved (the original defaults to a preview).
pub fn organize(folder: &str, dry_run: bool) -> Result<String, String> {
    let dir = check_dir(folder)?;
    let mut moved = 0usize;
    let mut lines = Vec::new();
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    for name in names {
        let ext = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or("");
        let cat = category_of(ext);
        lines.push(format!("  {name}  →  {cat}/"));
        if !dry_run {
            let dst_dir = dir.join(cat);
            fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;
            let mut dst = dst_dir.join(&name);
            if dst.exists() {
                let stem = Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or(&name);
                let ext2 = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or("");
                dst = if ext2.is_empty() {
                    dst_dir.join(format!("{stem}_{}", now_stamp()))
                } else {
                    dst_dir.join(format!("{stem}_{}.{ext2}", now_stamp()))
                };
            }
            fs::rename(dir.join(&name), dst).map_err(|e| e.to_string())?;
        }
        moved += 1;
    }
    let head = if dry_run { "PREVIEW — nothing moved" } else { "MOVED" };
    Ok(format!("{head}\n{moved} file(s)\n\n{}", lines.join("\n")))
}

/// Removable / USB drives, detected the same way as the original:
/// the mount point or mount options, depending on the platform.
pub fn removable_drives() -> String {
    let disks = sysinfo::Disks::new_with_refreshed_list().ok();
    let mut lines = Vec::new();
    if let Some(disks) = disks {
        for disk in disks.iter() {
            let mount = disk.mount_point().to_string_lossy().to_lowercase();
            let removable = disk.is_removable() || mount.starts_with("/media")
                || mount.starts_with("/run/media") || mount.starts_with("/volumes");
            if removable {
                lines.push(format!(
                    "  🔌 {}  {}  {} free / {}",
                    disk.name().to_string_lossy(),
                    disk.mount_point().display(),
                    human_size(disk.available_space() as f64),
                    human_size(disk.total_space() as f64),
                ));
            }
        }
    }
    if lines.is_empty() {
        "no removable drives detected".into()
    } else {
        lines.join("\n")
    }
}

/// One group of identical files; the first path is the one kept on delete.
pub type DupeGroup = Vec<String>;

#[derive(Debug, Serialize)]
pub struct DupeScan {
    pub scanned_groups: usize,
    pub duplicate_groups: Vec<DupeGroup>,
    pub wasted: u64,
}

/// Find duplicate files in three stages, exactly like the original:
/// group by size, hash the first 8 KB with MD5, then confirm with a full SHA-256.
pub fn find_dupes(folder: &str) -> Result<DupeScan, String> {
    let dir = check_dir(folder)?;
    let mut by_size: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
    for entry in walkdir::WalkDir::new(&dir).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(size) = entry.metadata().map(|m| m.len()) {
            if size > 0 {
                by_size.entry(size).or_default().push(entry.path().to_path_buf());
            }
        }
    }
    let scanned_groups = by_size.len();

    let mut dupes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for paths in by_size.into_values().filter(|v| v.len() > 1) {
        let mut by_prefix: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for path in paths {
            let display = path.to_string_lossy().into_owned();
            if let Some(hash) = HashAlgo::Md5.hash_file(&path, Some(8192)) {
                by_prefix.entry(hash).or_default().push(display);
            }
        }
        for paths in by_prefix.into_values().filter(|v| v.len() > 1) {
            for path in paths {
                let Some(full) = HashAlgo::Sha256.hash_file(Path::new(&path), None) else { continue };
                dupes.entry(full).or_default().push(path);
            }
        }
    }
    let mut groups: Vec<DupeGroup> =
        dupes.into_values().filter(|v| v.len() > 1).collect();
    // Deterministic keep-first: the lexicographically first path of each group
    // is the one "Delete" keeps (the original kept whatever os.walk found first).
    for group in groups.iter_mut() {
        group.sort();
    }
    groups.sort_by(|a, b| a[0].cmp(&b[0]));
    let wasted = groups.iter()
        .filter_map(|g| fs::metadata(&g[0]).ok().map(|m| m.len() * (g.len() as u64 - 1)))
        .sum();
    Ok(DupeScan { scanned_groups, duplicate_groups: groups, wasted })
}

/// Delete every file except the first of each group.
pub fn delete_dupes(groups: &[DupeGroup]) -> Result<(usize, u64), String> {
    let victims: Vec<&String> = groups.iter().flat_map(|g| g.iter().skip(1)).collect();
    let mut deleted = 0usize;
    let mut freed = 0u64;
    for path in victims {
        let meta = fs::metadata(path).ok();
        match fs::remove_file(path) {
            Ok(()) => {
                deleted += 1;
                if let Some(m) = meta {
                    freed += m.len();
                }
            }
            Err(_) => continue,
        }
    }
    Ok((deleted, freed))
}

/// Case mode of the Bulk Rename tool.
#[derive(Debug, Clone, Copy)]
pub enum Case {
    Keep,
    Lower,
    Upper,
    Title,
}

impl Case {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "keep" => Ok(Case::Keep),
            "lower" => Ok(Case::Lower),
            "UPPER" => Ok(Case::Upper),
            "Title" => Ok(Case::Title),
            other => Err(format!("unknown case mode: {other}")),
        }
    }
}

#[cfg(windows)]
fn normcase(s: &str) -> String {
    s.to_lowercase()
}

#[cfg(not(windows))]
fn normcase(s: &str) -> String {
    s.to_string()
}

/// Rename the files in a folder (not recursive): replace (string or regex),
/// change case, add prefix/suffix. Dry run lists what would happen.
#[allow(clippy::too_many_arguments)]
pub fn bulk_rename(
    folder: &str,
    find: &str,
    replace: &str,
    prefix: &str,
    suffix: &str,
    case: Case,
    use_regex: bool,
    dry_run: bool,
) -> Result<String, String> {
    let dir = check_dir(folder)?;
    let regex = if use_regex && !find.is_empty() {
        Some(regex::Regex::new(find).map_err(|e| format!("bad regex: {e}"))?)
    } else {
        None
    };
    let mut lines = Vec::new();
    let mut renamed = 0usize;
    let mut skipped = 0usize;
    let mut planned: BTreeSet<String> = BTreeSet::new();

    let mut names: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();

    for name in names {
        let path = Path::new(&name);
        let (stem, ext) = match path.extension().and_then(|e| e.to_str()) {
            // os.path.splitext keeps the dot on the extension.
            Some(ext) => (name[..name.len() - ext.len() - 1].to_string(), format!(".{ext}")),
            None => (name.clone(), String::new()),
        };
        let mut base = stem;
        if let Some(rx) = &regex {
            // The original tool is Python, so replacements written as \1 still work.
            base = rx.replace_all(&base, py_backrefs_to_rust(replace)).into_owned();
        } else if !find.is_empty() {
            base = base.replace(find, replace);
        }
        base = match case {
            Case::Keep => base,
            Case::Lower => base.to_lowercase(),
            Case::Upper => base.to_uppercase(),
            Case::Title => title_case(&base),
        };
        let new = format!("{prefix}{base}{suffix}{ext}");
        if new == name {
            continue;
        }
        let target = dir.join(&new);
        let same_target = match (fs::canonicalize(&target), fs::canonicalize(dir.join(&name))) {
            (Ok(t), Ok(s)) => t == s,
            _ => false,
        };
        if (target.exists() && !same_target) || planned.contains(&normcase(&new)) {
            lines.push(format!("  {name}  ⚠ skipped — target exists: {new}"));
            skipped += 1;
            continue;
        }
        planned.insert(normcase(&new));
        lines.push(format!("  {name}  →  {new}"));
        renamed += 1;
        if !dry_run {
            fs::rename(dir.join(&name), target).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    let head = if dry_run { "PREVIEW — nothing renamed" } else { "RENAMED" };
    let tail = if skipped > 0 { format!("\n\n⚠ {skipped} skipped (target exists)") } else { String::new() };
    Ok(format!("{head}\n{renamed} file(s){tail}\n\n{}", lines.join("\n")))
}

/// Split a file into `<stem>.partNNN` chunks next to the source.
pub fn split_file(path: &str, chunk_mb: f64) -> Result<String, String> {
    let src = check_file(path)?;
    let chunk = (chunk_mb * 1024.0 * 1024.0) as u64;
    if chunk < 1024 {
        return Err("chunk too small".into());
    }
    let mut file = fs::File::open(&src).map_err(|e| e.to_string())?;
    let mut n = 0u32;
    loop {
        let mut buf = vec![0u8; chunk as usize];
        let mut filled = 0usize;
        while filled < buf.len() {
            match file.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(got) => filled += got,
                Err(e) => return Err(e.to_string()),
            }
        }
        if filled == 0 {
            break;
        }
        n += 1;
        let dst = src.with_file_name(format!(
            "{}.part{n:03}",
            src.file_name().and_then(|s| s.to_str()).unwrap_or("file")
        ));
        fs::write(&dst, &buf[..filled]).map_err(|e| e.to_string())?;
    }
    if n == 0 {
        return Err("file is empty".into());
    }
    Ok(format!("created {n} part(s) next to the source file"))
}

/// Merge `<stem>.partNNN` files into `<stem>.merged`.
pub fn merge_parts(first_part: &str) -> Result<String, String> {
    let first = check_file(first_part)?;
    let base = strip_part_suffix(&first).ok_or("file name must end in .partNNN")?;
    let folder = base.parent().unwrap_or(Path::new("."));
    let stem = base.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let mut parts: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|s| s.to_str())
            .is_some_and(|n| n.starts_with(&format!("{stem}.part")) && n[stem.len() + 5..].chars().all(|c| c.is_ascii_digit())))
        .collect();
    parts.sort();
    if parts.is_empty() {
        return Err("no .partNNN files found".into());
    }
    let count = parts.len();
    let dst = base.with_file_name(format!("{stem}.merged"));
    let out = fs::File::create(&dst).map_err(|e| e.to_string())?;
    let mut writer = BufWriter::new(out);
    for part in &parts {
        let data = fs::read(part).map_err(|e| e.to_string())?;
        writer.write_all(&data).map_err(|e| e.to_string())?;
    }
    writer.flush().map_err(|e| e.to_string())?;
    Ok(format!("merged {count} parts → {}", dst.display()))
}

/// `archive.zip.part001` → `archive.zip`
fn strip_part_suffix(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let idx = name.rfind(".part")?;
    if !name[idx + 5..].chars().all(|c| c.is_ascii_digit()) || name[idx + 5..].is_empty() {
        return None;
    }
    Some(path.with_file_name(&name[..idx]))
}

/// Every digest algorithm of the Checksum tool, in the original's order.
pub const CHECKSUM_ALGOS: [&str; 6] = ["md5", "sha1", "sha256", "sha512", "sha3_256", "blake2b"];

pub fn checksum_report(path: &str, expected: &str) -> Result<String, String> {
    let file = check_file(path)?;
    let size = fs::metadata(&file).map_err(|e| e.to_string())?.len();
    let mut lines = vec![format!(" size   : {}", human_size(size as f64))];
    let mut hashes = Vec::new();
    for algo in CHECKSUM_ALGOS {
        let value = digest_file(&file, algo)?;
        hashes.push(value.clone());
        lines.push(format!(" {algo:<9}: {value}"));
    }
    let expected = expected.trim().to_lowercase();
    if !expected.is_empty() {
        lines.push(String::new());
        lines.push(if hashes.iter().any(|h| *h == expected) { " ✓ MATCH".into() } else { " ✗ MISMATCH".into() });
    }
    Ok(lines.join("\n"))
}

/// Hash a file in 1 MB batches.
fn digest_file(path: &Path, algo: &str) -> Result<String, String> {
    HashAlgo::parse(algo)?.hash_file(path, None)
        .ok_or_else(|| format!("cannot hash with {algo}"))
}

/// Compress a folder into `<folder>.zip` (recursive, relative paths inside).
pub fn zip_compress(folder: &str) -> Result<String, String> {
    let dir = check_dir(folder)?;
    let zip_name = format!(
        "{}.zip",
        dir.file_name().and_then(|s| s.to_str()).ok_or("invalid folder name")?
    );
    let dst = dir.parent().unwrap_or(Path::new(".")).join(zip_name);
    let file = fs::File::create(&dst).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0usize;
    for entry in walkdir::WalkDir::new(&dir).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        let rel = entry.path().strip_prefix(&dir).map_err(|e| e.to_string())?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let name = rel.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_dir() {
            zip.add_directory(name, options).map_err(|e| e.to_string())?;
        } else {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            let data = fs::read(entry.path()).map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
            count += 1;
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    let size = fs::metadata(&dst).map_err(|e| e.to_string())?.len();
    Ok(format!("{count} files → {}\n{}", dst.display(), human_size(size as f64)))
}

/// Extract an archive, refusing entries that escape the target folder
/// (zip-slip protection, like the original).
pub fn zip_extract(archive: &str, target: &str) -> Result<String, String> {
    let src = check_file(archive)?;
    let dst = if target.trim().is_empty() {
        src.with_extension("")
    } else {
        PathBuf::from(target)
    };
    fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
    let real_dst = fs::canonicalize(&dst).map_err(|e| e.to_string())?;
    let file = fs::File::open(&src).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let entries = zip.len();
    for i in 0..entries {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("unsafe path in archive: {}", entry.name().map(|n| n.to_string()).unwrap_or_default()));
        };
        let full = dst.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&full).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if let Ok(actual) = fs::canonicalize(full.parent().unwrap_or(&real_dst)) {
            if !actual.starts_with(&real_dst) {
                return Err(format!("unsafe path in archive: {}", entry.name().map(|n| n.to_string()).unwrap_or_default()));
            }
        }
        let mut out = fs::File::create(&full).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(format!("extracted {entries} entries → {}", dst.display()))
}

/// Encode a file to `<file>.b64` and return a short preview.
pub fn base64_encode_file(path: &str) -> Result<String, String> {
    let src = check_file(path)?;
    let data = fs::read(&src).map_err(|e| e.to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&data);
    let dst = src.with_file_name(format!(
        "{}.b64",
        src.file_name().and_then(|s| s.to_str()).ok_or("invalid file name")?
    ));
    fs::write(&dst, &encoded).map_err(|e| e.to_string())?;
    let preview: String = encoded.chars().take(2000).collect();
    Ok(format!("encoded → {}\n{}\n\n{preview}…", dst.display(), human_size(encoded.len() as f64)))
}

/// Decode a `.b64` file (or any text file) back to binary.
pub fn base64_decode_file(path: &str) -> Result<String, String> {
    let src = check_file(path)?;
    let text = fs::read_to_string(&src).map_err(|e| e.to_string())?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|e| format!("not valid Base64: {e}"))?;
    let name = src.file_name().and_then(|s| s.to_str()).ok_or("invalid file name")?;
    let dst = if name.ends_with(".b64") {
        src.with_file_name(name[..name.len() - 4].to_string())
    } else {
        src.with_file_name(format!("{name}.bin"))
    };
    fs::write(&dst, &raw).map_err(|e| e.to_string())?;
    Ok(format!("decoded → {}\n{}", dst.display(), human_size(raw.len() as f64)))
}

/// CSV → JSON: one object per row, BOM tolerated, missing cells become null.
pub fn csv_to_json(path: &str) -> Result<String, String> {
    let src = check_file(path)?;
    let mut text = fs::read_to_string(&src).map_err(|e| e.to_string())?;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true) // Python's csv.DictReader accepts ragged rows
        .from_reader(text.as_bytes());
    let headers = reader.headers().map_err(|e| e.to_string())?.clone();
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| e.to_string())?;
        let mut object = serde_json::Map::new();
        for (i, header) in headers.iter().enumerate() {
            let value = record.get(i).map(|v| serde_json::Value::String(v.to_string()))
                .unwrap_or(serde_json::Value::Null);
            object.insert(header.to_string(), value);
        }
        rows.push(serde_json::Value::Object(object));
    }
    let dst = without_extension(&src, "json");
    crate::settings::write_json_atomically(&dst, &rows)?;
    let preview = serde_json::to_string_pretty(&rows.iter().take(20).collect::<Vec<_>>())
        .map_err(|e| e.to_string())?;
    Ok(format!("{} rows → {}\n\n{preview}", rows.len(), dst.display()))
}

/// JSON → CSV: columns in first-seen order; objects/arrays are JSON-encoded.
pub fn json_to_csv(path: &str) -> Result<String, String> {
    let src = check_file(path)?;
    let text = fs::read_to_string(&src).map_err(|e| e.to_string())?;
    let data: Vec<serde_json::Value> = serde_json::from_str(&text)
        .map_err(|_| "JSON must be a non-empty array of objects".to_string())?;
    if data.is_empty() {
        return Err("JSON must be a non-empty array of objects".into());
    }
    let mut cols: Vec<String> = Vec::new();
    for row in &data {
        if let Some(map) = row.as_object() {
            for key in map.keys() {
                if !cols.contains(key) {
                    cols.push(key.clone());
                }
            }
        }
    }
    let dst = without_extension(&src, "csv");
    let file = fs::File::create(&dst).map_err(|e| e.to_string())?;
    let mut writer = csv::Writer::from_writer(file);
    writer.write_record(&cols).map_err(|e| e.to_string())?;
    for row in &data {
        let cells: Vec<String> = cols.iter().map(|col| {
            match row.get(col) {
                None | Some(serde_json::Value::Null) => String::new(),
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(serde_json::Value::Bool(b)) => b.to_string(),
                Some(serde_json::Value::Number(n)) => n.to_string(),
                Some(other) => serde_json::to_string(other).unwrap_or_default(),
            }
        }).collect();
        writer.write_record(&cells).map_err(|e| e.to_string())?;
    }
    writer.flush().map_err(|e| e.to_string())?;
    Ok(format!("{} rows → {}\ncolumns: {}", data.len(), dst.display(), cols.join(", ")))
}

fn without_extension(path: &Path, new_ext: &str) -> PathBuf {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    path.with_file_name(format!("{stem}.{new_ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const CONTENT: &[u8] = b"hello toolbox\n";

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn write(path: &Path, data: &[u8]) -> PathBuf {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, data).unwrap();
        path.to_path_buf()
    }

    #[test]
    fn organizer_sorts_by_category() {
        let d = dir();
        for name in ["img.png", "IMG2.PNG", "note.txt", "script.py", ".hidden", "weird.xyz"] {
            write(&d.path().join(name), b"x");
        }
        let report = organize(d.path().to_str().unwrap(), true).unwrap();
        assert!(report.contains("PREVIEW") && report.contains("5 file(s)"), "{report}");
        assert!(d.path().join("img.png").exists(), "dry run moves nothing");

        let report = organize(d.path().to_str().unwrap(), false).unwrap();
        assert!(report.contains("MOVED"), "{report}");
        assert!(d.path().join("Images/img.png").is_file());
        assert!(d.path().join("Images/IMG2.PNG").is_file(), "extension match is case-insensitive");
        assert!(d.path().join("Documents/note.txt").is_file());
        assert!(d.path().join("Code/script.py").is_file());
        assert!(d.path().join("Other/weird.xyz").is_file());
        assert!(d.path().join(".hidden").is_file(), "hidden files stay");
    }

    #[test]
    fn organizer_renames_on_conflict() {
        let d = dir();
        fs::create_dir(d.path().join("Images")).unwrap();
        write(&d.path().join("Images/img.png"), b"existing");
        write(&d.path().join("img.png"), b"new");
        organize(d.path().to_str().unwrap(), false).unwrap();
        let moved: Vec<_> = fs::read_dir(d.path().join("Images")).unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect();
        assert!(moved.iter().any(|n| n.starts_with("img_") && n.ends_with(".png")));
    }

    #[test]
    fn category_map_matches_the_original() {
        assert_eq!(category_of(".PNG"), "Images");
        assert_eq!(category_of(".zip"), "Archives");
        assert_eq!(category_of(".rs"), "Code");
        assert_eq!(category_of(".woff2"), "Fonts");
        assert_eq!(category_of(".xyz"), "Other");
    }

    #[test]
    fn dupes_find_and_delete() {
        let d = dir();
        write(&d.path().join("zz.bin"), CONTENT);
        write(&d.path().join("aa copy.bin"), CONTENT);
        write(&d.path().join("sub/deep/aa again.bin"), CONTENT);
        write(&d.path().join("other.bin"), b"different");
        let scan = find_dupes(d.path().to_str().unwrap()).unwrap();
        assert_eq!(scan.duplicate_groups.len(), 1, "{:?}", scan.duplicate_groups);
        let group = &scan.duplicate_groups[0];
        assert_eq!(group.len(), 3);
        assert_eq!(group[0], d.path().join("aa copy.bin").to_string_lossy(), "sorted, keep-first");
        assert_eq!(scan.wasted, CONTENT.len() as u64 * 2);

        let (deleted, freed) = delete_dupes(&scan.duplicate_groups).unwrap();
        assert_eq!((deleted, freed), (2, CONTENT.len() as u64 * 2));
        assert!(d.path().join("aa copy.bin").is_file(), "the first path is kept");
        assert!(!d.path().join("zz.bin").exists());
        assert!(d.path().join("other.bin").is_file());
    }

    #[test]
    fn rename_plans_and_executes() {
        let d = dir();
        write(&d.path().join("A file.txt"), CONTENT);
        write(&d.path().join("B file.md"), CONTENT);

        let report = bulk_rename(d.path().to_str().unwrap(), "file", "doc", "p-", "-s",
            Case::Keep, false, true).unwrap();
        assert!(report.contains("PREVIEW") && report.contains("p-A doc-s.txt"), "{report}");
        assert!(d.path().join("A file.txt").exists());

        let report = bulk_rename(d.path().to_str().unwrap(), "file", "doc", "p-", "-s",
            Case::Keep, false, false).unwrap();
        assert!(report.contains("RENAMED") && report.contains("2 file(s)"), "{report}");
        assert!(d.path().join("p-A doc-s.txt").is_file());
        assert!(d.path().join("p-B doc-s.md").is_file());
    }

    #[test]
    fn rename_regex_case_and_skips() {
        let d = dir();
        write(&d.path().join("report-01.txt"), CONTENT);
        write(&d.path().join("report-02.txt"), CONTENT);
        write(&d.path().join("My Report.txt"), CONTENT);

        // Regex on the stem + Title case ("report-01" -> "R01").
        let report = bulk_rename(d.path().to_str().unwrap(), "^report-", "r", "", "",
            Case::Title, true, false).unwrap();
        assert!(d.path().join("R01.txt").is_file(), "{report}");
        assert!(d.path().join("My Report.txt").is_file(), "{report}");

        // A rename onto an existing name is skipped, never overwritten.
        let report = bulk_rename(d.path().to_str().unwrap(), "R01", "R02", "", "",
            Case::Keep, false, false).unwrap();
        assert!(report.contains("skipped"), "{report}");
        assert!(d.path().join("R01.txt").is_file(), "the existing R02.txt was kept");
        assert!(d.path().join("R02.txt").is_file());
        assert!(bulk_rename(d.path().to_str().unwrap(), "([", "x", "", "", Case::Keep, true, false)
            .unwrap_err().contains("bad regex"));

        // Plain upper-casing: like the original, the extension's case is kept.
        let report = bulk_rename(d.path().to_str().unwrap(), "", "", "", "", Case::Upper,
            false, false).unwrap();
        assert!(report.contains("1 file(s)") && report.contains("MY REPORT.txt"), "{report}");
        assert!(d.path().join("MY REPORT.txt").is_file(), "{report}");
        assert!(!d.path().join("R01.TXT").exists(), "R01.txt is already in the right case");
    }

    #[test]
    fn split_and_merge_round_trip() {
        let d = dir();
        let src = write(&d.path().join("big.bin"), &vec![7u8; 3500]);
        let report = split_file(src.to_str().unwrap(), 0.001).unwrap(); // ~1 KB chunks
        assert!(report.contains("created 4 part(s)"), "{report}");
        for i in 1..=4 {
            assert!(d.path().join(format!("big.bin.part00{i}")).is_file());
        }
        let report = merge_parts(d.path().join("big.bin.part001").to_str().unwrap()).unwrap();
        assert!(report.contains("merged 4 parts"), "{report}");
        let merged = fs::read(d.path().join("big.bin.merged")).unwrap();
        assert_eq!(merged.len(), 3500);
        assert!(merged.iter().all(|b| *b == 7));
        assert!(merge_parts(d.path().join("big.bin").to_str().unwrap()).is_err());
    }

    #[test]
    fn checksum_matches_reference_values() {
        let d = dir();
        let file = write(&d.path().join("data.txt"), CONTENT);
        let report = checksum_report(file.to_str().unwrap(), "").unwrap();
        for value in [
            "md5      : 31166e547f078c80daea16b0e728bb96",
            "sha1     : e87fba286aa209f21c19dd741b0dc2519dac2f91",
            "sha256   : d162172a1468c6af9eef0cfbf5631a2b927e37434395440592fc80f9bdc70e49",
            "sha512   : feadc16677768fc83f5d44136f048312f05cc8927ab1102a3caa4335653054cf186bf879e910df84ac3a11329d92cfe149ea40ff88784a336d7dfeb6825e46da",
            "sha3_256 : 99789fed3ddf9ed6dbe25e00bf6fa14824477b398d460d9da1d771a4c28b5252",
            "blake2b  : 84c72d0d135e9a6f9a46a82967d0206ee0576e3742e27609752ea9c846784fed755e48555c1b72a6366e17e921d6fa93b250cda664d0007376ff50e68e50801d",
        ] {
            assert!(report.contains(value), "missing [{value}] in:\n{report}");
        }
        assert!(checksum_report(file.to_str().unwrap(), "31166E547F078C80DAEA16B0E728BB96").unwrap().contains("✓ MATCH"));
        assert!(checksum_report(file.to_str().unwrap(), "deadbeef").unwrap().contains("✗ MISMATCH"));
    }

    #[test]
    fn zip_round_trip() {
        let d = dir();
        write(&d.path().join("src/a.txt"), CONTENT);
        fs::create_dir(d.path().join("src/sub")).unwrap();
        write(&d.path().join("src/sub/b.txt"), b"nested");

        let report = zip_compress(d.path().join("src").to_str().unwrap()).unwrap();
        assert!(report.contains("2 files"), "{report}");
        let zip_path = d.path().join("src.zip");
        assert!(zip_path.is_file());

        let target = d.path().join("out");
        let report = zip_extract(zip_path.to_str().unwrap(), target.to_str().unwrap()).unwrap();
        assert!(report.contains("extracted"), "{report}");
        assert_eq!(fs::read(target.join("a.txt")).unwrap(), CONTENT);
        assert_eq!(fs::read(target.join("sub/b.txt")).unwrap(), b"nested");
    }

    #[test]
    fn base64_round_trip() {
        let d = dir();
        let file = write(&d.path().join("photo.bin"), CONTENT);
        let report = base64_encode_file(file.to_str().unwrap()).unwrap();
        assert!(report.contains("encoded →") && report.contains("aGVsbG8gdG9vbGJveAo="), "{report}");
        let b64 = d.path().join("photo.bin.b64");
        assert_eq!(fs::read_to_string(&b64).unwrap(), "aGVsbG8gdG9vbGJveAo=");

        let report = base64_decode_file(b64.to_str().unwrap()).unwrap();
        assert!(report.contains("decoded →"), "{report}");
        assert_eq!(fs::read(d.path().join("photo.bin")).unwrap(), CONTENT);
        assert!(base64_decode_file(file.to_str().unwrap()).is_err(), "binary input is not Base64 text");
    }

    #[test]
    fn csv_json_round_trip() {
        let d = dir();
        let csv = write(&d.path().join("table.csv"),
            b"name,age,city\nAmina,30,Cairo\n\"Li, Wei\",25,\nOld,,Tokyo\nShort,30\n");
        let report = csv_to_json(csv.to_str().unwrap()).unwrap();
        assert!(report.contains("4 rows"), "{report}");
        let json: Vec<serde_json::Value> = serde_json::from_str(
            &fs::read_to_string(d.path().join("table.json")).unwrap()).unwrap();
        assert_eq!(json[0]["name"], "Amina");
        assert_eq!(json[1]["name"], "Li, Wei", "quoted fields keep their commas");
        assert_eq!(json[1]["city"], serde_json::Value::String(String::new()),
            "an empty trailing cell stays an empty string");
        assert_eq!(json[2]["age"], serde_json::Value::String(String::new()));
        assert_eq!(json[3]["city"], serde_json::Value::Null, "a short row is padded with null");

        let report = json_to_csv(d.path().join("table.json").to_str().unwrap()).unwrap();
        assert!(report.contains("4 rows") && report.contains("columns: name, age, city"), "{report}");
        let text = fs::read_to_string(d.path().join("table.csv")).unwrap();
        assert!(text.starts_with("name,age,city"), "{text}");
        assert!(text.contains("Li, Wei"));
    }

    #[test]
    fn json_to_csv_encodes_nested_values() {
        let d = dir();
        let json = write(&d.path().join("rows.json"),
            br#"[{"a": 1, "b": {"x": [1,2]}, "c": true, "d": null}]"#);
        let report = json_to_csv(json.to_str().unwrap()).unwrap();
        assert!(report.contains("columns: a, b, c, d"), "{report}");
        let mut reader = csv::Reader::from_path(d.path().join("rows.csv")).unwrap();
        let headers = reader.headers().unwrap().clone();
        assert_eq!(headers, csv::StringRecord::from(vec!["a", "b", "c", "d"]));
        let row = reader.records().next().unwrap().unwrap();
        assert_eq!(&row[0], "1");
        assert_eq!(&row[1], "{\"x\":[1,2]}", "objects are JSON-encoded");
        assert_eq!(&row[2], "true");
        assert_eq!(&row[3], "");
        assert!(json_to_csv(d.path().join("rows.csv").to_str().unwrap()).is_err());
    }

    #[test]
    fn missing_paths_are_clean_errors() {
        assert!(organize("/no/such/folder", true).unwrap_err().contains("folder not found"));
        assert!(checksum_report("/no/such/file", "").unwrap_err().contains("file not found"));
        assert!(zip_extract("/no/such.zip", "").unwrap_err().contains("file not found"));
        assert!(split_file("/no/such/file", 1.0).unwrap_err().contains("file not found"));
        let d = dir();
        let real = write(&d.path().join("real.bin"), CONTENT);
        assert!(split_file(real.to_str().unwrap(), 0.0).unwrap_err().contains("chunk too small"));
    }
}
