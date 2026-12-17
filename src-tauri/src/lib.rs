//! Tauri shell: a thin adapter that exposes the `toolbox-core` functions to
//! the front end as commands. Tool logic lives in the core crate; heavy work
//! runs on the blocking thread pool so the UI thread stays free.

use std::sync::Mutex;

use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use toolbox_core::files::DupeScan;
use toolbox_core::media_tools::{ColorInfo, QrImage};
use toolbox_core::net_tools as net;
use toolbox_core::productivity::{Backup, BackupFileInfo, Task, TasksStore};
use toolbox_core::productivity::NotesStore;
use toolbox_core::security::{PasswordReport, VaultEntry, VaultFile, VaultStore};
use toolbox_core::registry::{tool_by_id, TOOLS};
use toolbox_core::settings::{SETTINGS_FILE, Settings, Storage};
use toolbox_core::system::{Monitor, SystemSnapshot};
use toolbox_core::system_tools::{NetworkInfo, ProcRow};

struct AppState {
    storage: Storage,
    settings: Mutex<Settings>,
    monitor: Mutex<Monitor>,
    vault: Mutex<VaultSession>,
    tasks: TasksStore,
    notes: NotesStore,
    http: reqwest::Client,
    ports_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ai_history: Mutex<Vec<(String, String)>>,
    portable: bool,
    // PolyBuild streaming + history (step 6)
    pb_log: std::sync::Arc<Mutex<Vec<String>>>,
    pb_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    // Local LLM streaming + session (step 6)
    llm_stream: std::sync::Arc<Mutex<Vec<String>>>,
    llm_done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    llm_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    llm_messages: std::sync::Arc<Mutex<Vec<serde_json::Value>>>,
}

/// The unlocked vault kept in memory: name, master password and entries —
/// cleared by `vault_lock`, like `self._vault_lock_now` in the original.
struct VaultSession {
    store: VaultStore,
    name: String,
    password: String,
    entries: Vec<VaultEntry>,
    unlocked: bool,
}

#[derive(Serialize)]
struct AppInfo {
    name: String,
    version: String,
    /// Folder holding settings and other user files.
    data_dir: String,
    /// True when that folder is next to the executable instead of the OS data folder.
    portable: bool,
}

#[derive(Serialize)]
struct DeleteResult {
    deleted: usize,
    freed: u64,
}

/// Where user files live: next to the executable if the Python version's
/// settings file or a `portable.txt` marker is there (portable mode), otherwise
/// the operating system's application-data folder.
fn resolve_data_dir(
    app: &AppHandle,
) -> Result<(std::path::PathBuf, bool), Box<dyn std::error::Error>> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join(SETTINGS_FILE).exists() || dir.join("portable.txt").exists() {
                return Ok((dir.to_path_buf(), true));
            }
        }
    }
    Ok((app.path().app_data_dir()?, false))
}

/// Run a core (blocking) function on the blocking thread pool.
async fn run_blocking<T, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

fn lock_settings(state: &AppState) -> std::sync::MutexGuard<'_, Settings> {
    // A panic while the lock was held would be a programming error; the
    // guard is still recoverable and the settings are plain data.
    state.settings.lock().unwrap_or_else(|e| e.into_inner())
}

// ─── Shell commands ──────────────────────────────────────────────────────────

#[tauri::command]
/// Built-in tools plus any tools declared by plugins (same JSON shape).
fn list_tools(state: State<'_, AppState>) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = TOOLS.iter()
        .map(|tool| serde_json::to_value(tool).unwrap_or(serde_json::Value::Null))
        .collect();
    let scan = plugins_scan_all(&state);
    let builtin_ids: std::collections::HashSet<&str> =
        TOOLS.iter().map(|tool| tool.id).collect();
    for manifest in scan.manifests {
        if builtin_ids.contains(manifest.tid.as_str()) {
            continue; // a plugin can never shadow a built-in tool
        }
        out.push(json!({
            "id": manifest.tid,
            "title": manifest.title,
            "section": manifest.section,
            "icon": manifest.icon,
            "keywords": format!("{} {}", manifest.keywords, manifest.title),
            "plugin": true,
        }));
    }
    out
}

/// Scan every plugin folder the app knows about.
fn plugins_scan_all(state: &AppState) -> PluginScan {
    let exe_dir = std::env::current_exe().ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()));
    let mut dirs = Vec::new();
    if let Some(dir) = exe_dir {
        dirs.push(dir.join("plugins"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("plugins"));
    }
    dirs.push(state.storage.data_dir().join("plugins"));
    let scan = toolbox_core::plugins::scan(&dirs);
    PluginScan { manifests: scan.manifests, errors: scan.errors }
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    lock_settings(&state).clone()
}

#[tauri::command(async)]
async fn update_settings(state: State<'_, AppState>, patch: Value) -> Result<Settings, String> {
    let mut settings = lock_settings(&state);
    settings.apply_patch(&patch)?;
    state.storage.save_settings(&settings)?;
    Ok(settings.clone())
}

#[tauri::command(async)]
async fn toggle_favorite(state: State<'_, AppState>, tool_id: String) -> Result<Settings, String> {
    if tool_by_id(&tool_id).is_none() {
        return Err(format!("Unknown tool: {tool_id}"));
    }
    let mut settings = lock_settings(&state);
    settings.toggle_favorite(&tool_id);
    state.storage.save_settings(&settings)?;
    Ok(settings.clone())
}

#[tauri::command(async)]
async fn open_tool(state: State<'_, AppState>, tool_id: String) -> Result<Settings, String> {
    if tool_by_id(&tool_id).is_none() {
        return Err(format!("Unknown tool: {tool_id}"));
    }
    let mut settings = lock_settings(&state);
    settings.touch_recent(&tool_id);
    state.storage.save_settings(&settings)?;
    Ok(settings.clone())
}

#[tauri::command(async)]
async fn system_snapshot(state: State<'_, AppState>) -> Result<SystemSnapshot, String> {
    let mut monitor = state.monitor.lock().map_err(|e| e.to_string())?;
    Ok(monitor.snapshot())
}

#[tauri::command]
fn app_info(app: AppHandle, state: State<'_, AppState>) -> Result<AppInfo, String> {
    Ok(AppInfo {
        name: app.package_info().name.clone(),
        version: toolbox_core::version().to_string(),
        data_dir: state.storage.data_dir().display().to_string(),
        portable: state.portable,
    })
}

// ─── System tools ────────────────────────────────────────────────────────────

#[tauri::command(async)]
async fn system_report(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.storage.data_dir().display().to_string();
    run_blocking(move || toolbox_core::system_tools::system_report(&dir)).await
}

#[tauri::command(async)]
async fn list_processes(filter: String, sort_by: String) -> Result<Vec<ProcRow>, String> {
    run_blocking(move || toolbox_core::system_tools::list_processes(&filter, &sort_by)).await
}

#[tauri::command(async)]
async fn kill_process(pid: u32) -> Result<String, String> {
    run_blocking(move || toolbox_core::system_tools::kill_process(pid)).await
}

#[tauri::command(async)]
async fn network_info() -> Result<NetworkInfo, String> {
    run_blocking(|| Ok(toolbox_core::system_tools::network_info())).await
}

#[tauri::command(async)]
async fn public_ip() -> Result<String, String> {
    run_blocking(toolbox_core::system_tools::public_ip).await
}

#[tauri::command(async)]
async fn ping(host: String) -> Result<String, String> {
    run_blocking(move || Ok(toolbox_core::system_tools::ping(&host))).await
}

#[tauri::command(async)]
async fn dns_lookup(host: String) -> Result<String, String> {
    run_blocking(move || Ok(toolbox_core::system_tools::dns_lookup(&host))).await
}

#[tauri::command(async)]
async fn http_headers(url: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::system_tools::http_headers(&url)).await
}

#[tauri::command]
fn timezone_list() -> Vec<String> {
    toolbox_core::system_tools::timezone_list()
}

#[tauri::command]
fn tz_convert(from: String, to: String, when: String) -> Result<String, String> {
    toolbox_core::system_tools::tz_convert(&from, &to, &when)
}

// ─── Files tools ─────────────────────────────────────────────────────────────

#[tauri::command(async)]
async fn organize(folder: String, dry_run: bool) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::organize(&folder, dry_run)).await
}

#[tauri::command(async)]
async fn removable_drives() -> Result<String, String> {
    run_blocking(|| Ok(toolbox_core::files::removable_drives())).await
}

#[tauri::command(async)]
async fn find_dupes(folder: String) -> Result<DupeScan, String> {
    run_blocking(move || toolbox_core::files::find_dupes(&folder)).await
}

#[tauri::command(async)]
async fn delete_dupes(groups: Vec<Vec<String>>) -> Result<DeleteResult, String> {
    run_blocking(move || {
        let (deleted, freed) = toolbox_core::files::delete_dupes(&groups)?;
        Ok(DeleteResult { deleted, freed })
    })
    .await
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
async fn bulk_rename(
    folder: String,
    find: String,
    replace: String,
    prefix: String,
    suffix: String,
    case: String,
    use_regex: bool,
    dry_run: bool,
) -> Result<String, String> {
    run_blocking(move || {
        let case = toolbox_core::files::Case::parse(&case)?;
        toolbox_core::files::bulk_rename(
            &folder, &find, &replace, &prefix, &suffix, case, use_regex, dry_run,
        )
    })
    .await
}

#[tauri::command(async)]
async fn split_file(path: String, chunk_mb: f64) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::split_file(&path, chunk_mb)).await
}

#[tauri::command(async)]
async fn merge_parts(first_part: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::merge_parts(&first_part)).await
}

#[tauri::command(async)]
async fn checksum_report(path: String, expected: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::checksum_report(&path, &expected)).await
}

#[tauri::command(async)]
async fn zip_compress(folder: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::zip_compress(&folder)).await
}

#[tauri::command(async)]
async fn zip_extract(archive: String, target: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::zip_extract(&archive, &target)).await
}

#[tauri::command(async)]
async fn base64_encode_file(path: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::base64_encode_file(&path)).await
}

#[tauri::command(async)]
async fn base64_decode_file(path: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::base64_decode_file(&path)).await
}

#[tauri::command(async)]
async fn csv_to_json(path: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::csv_to_json(&path)).await
}

#[tauri::command(async)]
async fn json_to_csv(path: String) -> Result<String, String> {
    run_blocking(move || toolbox_core::files::json_to_csv(&path)).await
}

// ─── Text tools ──────────────────────────────────────────────────────────────

#[tauri::command]
fn count_text(text: String) -> String {
    toolbox_core::text_tools::count_text(&text)
}

#[tauri::command]
fn transform_text(op: String, text: String) -> Result<String, String> {
    toolbox_core::text_tools::transform(&op, &text)
}

#[tauri::command]
fn diff_texts(a: String, b: String) -> String {
    toolbox_core::text_tools::diff_text(&a, &b)
}

#[tauri::command]
fn encode_text(format: String, text: String) -> Result<String, String> {
    toolbox_core::text_tools::encode_text(&format, &text)
}

#[tauri::command]
fn decode_text(format: String, text: String) -> Result<String, String> {
    toolbox_core::text_tools::decode_text(&format, &text)
}

#[tauri::command]
fn json_action(action: String, text: String) -> Result<String, String> {
    toolbox_core::text_tools::json_action(&action, &text)
}

#[tauri::command]
fn regex_test(pattern: String, flags: String, text: String) -> Result<String, String> {
    toolbox_core::text_tools::regex_test(&pattern, &flags, &text)
}

#[tauri::command]
fn regex_replace(pattern: String, flags: String, replacement: String, text: String) -> Result<String, String> {
    toolbox_core::text_tools::regex_replace(&pattern, &flags, &replacement, &text)
}

#[tauri::command]
fn analyze_url(url: String) -> Result<String, String> {
    toolbox_core::text_tools::analyze_url(&url)
}

// ─── Security tools ──────────────────────────────────────────────────────────

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn generate_passwords(
    length: usize,
    lower: bool,
    upper: bool,
    digits: bool,
    symbols: bool,
    no_ambiguous: bool,
) -> Result<PasswordReport, String> {
    toolbox_core::security::generate_passwords(length, lower, upper, digits, symbols, no_ambiguous)
}

#[tauri::command]
fn hash_text(text: String) -> String {
    toolbox_core::security::hash_text(&text)
}

#[tauri::command]
fn generate_uuids(kind: String, name: String, count: usize) -> Result<Vec<String>, String> {
    toolbox_core::security::generate_uuids(&kind, &name, count)
}

fn vault_session(state: &AppState) -> std::sync::MutexGuard<'_, VaultSession> {
    state.vault.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
fn vault_list(state: State<'_, AppState>) -> Vec<String> {
    vault_session(&state).store.list()
}

#[tauri::command]
fn vault_new(state: State<'_, AppState>, name: String, password: String) -> Result<VaultFile, String> {
    let mut session = vault_session(&state);
    let name = session.store.create(&name, &password)?;
    session.name = name;
    session.password = password;
    session.entries = Vec::new();
    session.unlocked = true;
    Ok(VaultFile { entries: Vec::new() })
}

#[tauri::command]
fn vault_unlock(state: State<'_, AppState>, name: String, password: String) -> Result<VaultFile, String> {
    let mut session = vault_session(&state);
    let file = session.store.load(&name, &password)?;
    session.name = name;
    session.password = password;
    session.entries = file.entries.clone();
    session.unlocked = true;
    Ok(file)
}

#[tauri::command]
fn vault_lock(state: State<'_, AppState>) -> Result<(), String> {
    let mut session = vault_session(&state);
    *session = VaultSession {
        store: VaultStore::new(state.storage.data_dir()),
        name: String::new(),
        password: String::new(),
        entries: Vec::new(),
        unlocked: false,
    };
    Ok(())
}

fn require_unlocked(session: &VaultSession) -> Result<(), String> {
    if session.unlocked {
        Ok(())
    } else {
        Err("vault is locked".into())
    }
}

fn persist_vault(session: &VaultSession) -> Result<(), String> {
    session.store.save(&session.name, &session.password, &session.entries)
}

#[tauri::command]
fn vault_add_entry(state: State<'_, AppState>, entry: VaultEntry) -> Result<VaultFile, String> {
    let mut session = vault_session(&state);
    require_unlocked(&session)?;
    session.entries.push(entry);
    persist_vault(&session)?;
    Ok(VaultFile { entries: session.entries.clone() })
}

#[tauri::command]
fn vault_update_entry(state: State<'_, AppState>, index: usize, entry: VaultEntry) -> Result<VaultFile, String> {
    let mut session = vault_session(&state);
    require_unlocked(&session)?;
    if index >= session.entries.len() {
        return Err("no such entry".into());
    }
    session.entries[index] = entry;
    persist_vault(&session)?;
    Ok(VaultFile { entries: session.entries.clone() })
}

#[tauri::command]
fn vault_delete_entry(state: State<'_, AppState>, index: usize) -> Result<VaultFile, String> {
    let mut session = vault_session(&state);
    require_unlocked(&session)?;
    if index >= session.entries.len() {
        return Err("no such entry".into());
    }
    session.entries.remove(index);
    persist_vault(&session)?;
    Ok(VaultFile { entries: session.entries.clone() })
}

#[tauri::command]
fn vault_change_password(state: State<'_, AppState>, new_password: String) -> Result<(), String> {
    let mut session = vault_session(&state);
    require_unlocked(&session)?;
    if new_password.len() < 4 {
        return Err("Password too short (min 4)".into());
    }
    session.password = new_password;
    persist_vault(&session)
}

#[tauri::command]
fn vault_delete(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let mut session = vault_session(&state);
    require_unlocked(&session)?;
    session.store.delete(&session.name)?;
    let store = VaultStore::new(state.storage.data_dir());
    let names = store.list();
    *session = VaultSession { store, name: String::new(), password: String::new(), entries: Vec::new(), unlocked: false };
    Ok(names)
}

// ─── Data tools ──────────────────────────────────────────────────────────────

#[tauri::command]
fn fake_output(count: String, format: String) -> Result<String, String> {
    toolbox_core::data_tools::fake_output(&count, &format)
}

#[tauri::command]
fn pick_items(items: Vec<String>, count: String) -> Result<String, String> {
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    toolbox_core::data_tools::pick_items(&refs, &count)
}

#[tauri::command]
fn shuffle_items(items: Vec<String>) -> String {
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    toolbox_core::data_tools::shuffle_items(&refs)
}

#[tauri::command]
fn dice() -> u8 {
    toolbox_core::data_tools::dice()
}

#[tauri::command]
fn coin() -> String {
    toolbox_core::data_tools::coin().to_string()
}

#[tauri::command]
fn lorem(unit: String, count: String) -> Result<String, String> {
    toolbox_core::data_tools::lorem(&unit, &count)
}

// ─── Media tools ─────────────────────────────────────────────────────────────

#[tauri::command]
fn color_convert(format: String, value: String) -> Result<ColorInfo, String> {
    toolbox_core::media_tools::color_convert(&format, &value)
}

#[tauri::command]
fn palette_generate(base: String, scheme: String) -> Result<Vec<String>, String> {
    toolbox_core::media_tools::palette_generate(&base, &scheme)
}

#[tauri::command]
fn qr_generate(text: String, box_size: u32) -> Result<QrImage, String> {
    toolbox_core::media_tools::qr_generate(&text, box_size)
}

#[tauri::command]
fn image_process(path: String, op: String, width: String, height: String, format: String) -> Result<String, String> {
    toolbox_core::media_tools::image_process(&path, &op, &width, &height, &format)
}

// ─── Calc & Time tools ───────────────────────────────────────────────────────

#[tauri::command]
fn calc_eval(expr: String) -> Result<String, String> {
    toolbox_core::calc_tools::calc_result(&expr)
}

#[tauri::command]
fn units_convert(category: String, value: f64, from: String, to: String) -> Result<String, String> {
    toolbox_core::calc_tools::units_convert(&category, value, &from, &to)
}

#[tauri::command]
fn date_diff(d1: String, d2: String) -> Result<String, String> {
    toolbox_core::calc_tools::date_diff(&d1, &d2, chrono::Local::now().date_naive())
}

#[tauri::command]
fn timestamp_convert(value: f64) -> Result<String, String> {
    toolbox_core::calc_tools::timestamp_convert(value, chrono::Utc::now().timestamp() as f64)
}

// ─── Network tools (step 5) ──────────────────────────────────────────────────

#[tauri::command]
async fn ports_scan(
    state: State<'_, AppState>,
    host: String,
    range: String,
) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    // A new run resets the stop flag; Stop flips it and the scan winds down.
    state.ports_stop.store(false, Ordering::Relaxed);
    let stop = std::sync::Arc::clone(&state.ports_stop);
    let (host, range) = (host.clone(), range.clone());
    tauri::async_runtime::spawn_blocking(move || net::port_scan(&host, &range, stop))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn ports_stop(state: State<'_, AppState>) {
    use std::sync::atomic::Ordering;
    state.ports_stop.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn http_send(
    state: State<'_, AppState>,
    method: String,
    url: String,
    headers: String,
    body: String,
) -> Result<String, String> {
    net::http_client_send(&state.http, &method, &url, &headers, &body).await
}

fn api_key(state: &AppState, name: &str) -> String {
    state.settings.lock().unwrap_or_else(|e| e.into_inner())
        .api_keys.get(name).cloned().unwrap_or_default()
}

// ─── API tools (step 5) ──────────────────────────────────────────────────────

#[tauri::command]
async fn weather_fetch(state: State<'_, AppState>, city: String) -> Result<String, String> {
    let key = api_key(&state, "openweather");
    let lang = state.settings.lock().unwrap_or_else(|e| e.into_inner()).lang.clone();
    toolbox_core::api_tools::weather(&state.http, &city, &key, &lang).await
}

#[tauri::command]
async fn currency_fetch(state: State<'_, AppState>, amount: f64, from: String, to: String) -> Result<String, String> {
    toolbox_core::api_tools::currency(&state.http, amount, &from, &to).await
}

#[tauri::command]
async fn translate_fetch(state: State<'_, AppState>, text: String, src: String, dst: String) -> Result<String, String> {
    toolbox_core::api_tools::translate(&state.http, &text, &src, &dst).await
}

#[tauri::command]
async fn geoip_fetch(state: State<'_, AppState>, ip: String) -> Result<String, String> {
    let token = api_key(&state, "ipinfo");
    toolbox_core::api_tools::geoip(&state.http, &ip, &token).await
}

#[tauri::command]
async fn github_fetch(state: State<'_, AppState>, query: String) -> Result<String, String> {
    let token = api_key(&state, "github");
    toolbox_core::api_tools::github(&state.http, &query, &token).await
}

#[tauri::command]
async fn crypto_fetch(state: State<'_, AppState>, coins: String, vs: String) -> Result<String, String> {
    toolbox_core::api_tools::crypto(&state.http, &coins, &vs).await
}

#[tauri::command]
async fn news_fetch(state: State<'_, AppState>, topic: String, country: String) -> Result<String, String> {
    let key = api_key(&state, "newsapi");
    toolbox_core::api_tools::news(&state.http, &topic, &country, &key).await
}

#[tauri::command]
async fn shorten_fetch(state: State<'_, AppState>, url: String) -> Result<String, String> {
    toolbox_core::api_tools::shorten(&state.http, &url).await
}

#[tauri::command]
async fn fun_fetch(state: State<'_, AppState>, kind: String) -> Result<String, String> {
    // A time-seeded LCG stands in for the original's random.shuffle.
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x2545F4914F6CDD1D);
    let mut rand = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        seed >> 33
    };
    toolbox_core::api_tools::fun(&state.http, &kind, &mut rand).await
}

#[tauri::command]
async fn ai_ask(
    state: State<'_, AppState>,
    model: String,
    system: String,
    prompt: String,
) -> Result<String, String> {
    let key = api_key(&state, "openai");
    let base = api_key(&state, "openai_base");
    let mut history = state.ai_history.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let answer = toolbox_core::api_tools::ai_ask(
        &state.http, &key, &base, &model, &system, &mut history, &prompt).await?;
    *state.ai_history.lock().unwrap_or_else(|e| e.into_inner()) = history;
    Ok(answer)
}

#[tauri::command]
fn ai_new_chat(state: State<'_, AppState>) {
    state.ai_history.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[tauri::command]
async fn dictionary_fetch(state: State<'_, AppState>, word: String) -> Result<String, String> {
    toolbox_core::api_tools::dictionary(&state.http, &word).await
}

#[tauri::command]
async fn countries_fetch(state: State<'_, AppState>, name: String) -> Result<String, String> {
    toolbox_core::api_tools::countries(&state.http, &name).await
}

#[tauri::command]
async fn holidays_fetch(state: State<'_, AppState>, cc: String, year: String) -> Result<String, String> {
    toolbox_core::api_tools::holidays(&state.http, &cc, &year).await
}

#[tauri::command]
async fn wiki_fetch(state: State<'_, AppState>, topic: String, lang: String) -> Result<String, String> {
    toolbox_core::api_tools::wiki(&state.http, &topic, &lang).await
}

#[tauri::command]
async fn books_fetch(state: State<'_, AppState>, query: String) -> Result<String, String> {
    toolbox_core::api_tools::books(&state.http, &query).await
}

#[tauri::command]
async fn iss_fetch(state: State<'_, AppState>) -> Result<String, String> {
    toolbox_core::api_tools::iss(&state.http).await
}

// ─── Plugin system (step 7) ──────────────────────────────────────────────────

#[derive(serde::Serialize)]
struct PluginScan {
    manifests: Vec<toolbox_core::plugins::PluginManifest>,
    errors: Vec<(String, String)>,
}

/// The machine facts a plugin page can reference with `{Key}` placeholders.
fn plugin_facts(state: &AppState) -> std::collections::BTreeMap<String, String> {
    let mut facts = std::collections::BTreeMap::new();
    facts.insert("OS".into(), std::env::consts::OS.into());
    facts.insert("Arch".into(), std::env::consts::ARCH.into());
    facts.insert("Family".into(), std::env::consts::FAMILY.into());
    facts.insert("User".into(), std::env::var("USER").unwrap_or_default());
    facts.insert("Host".into(), std::env::var("HOSTNAME").unwrap_or_default());
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get().to_string()).unwrap_or_else(|_| "?".into());
    facts.insert("CPUs".into(), cpus);
    let snapshot = state.monitor.lock().unwrap_or_else(|e| e.into_inner()).snapshot();
    facts.insert("CPU".into(), snapshot.cpu_name);
    facts.insert("RAM".into(), format!("{:.1} GB", snapshot.mem_total as f64 / (1 << 30) as f64));
    facts
}

/// Expand `{Key}` placeholders from fields, then machine facts.
fn expand_placeholders(
    text: &str,
    fields: &std::collections::BTreeMap<String, String>,
    facts: &std::collections::BTreeMap<String, String>,
) -> String {
    let mut out = text.to_string();
    for (key, value) in fields.iter().chain(facts.iter()) {
        let needle = format!("{{{key}}}");
        if out.contains(&needle) {
            out = out.replace(&needle, value);
        }
    }
    out
}

#[tauri::command]
fn plugins_list(state: State<'_, AppState>) -> PluginScan {
    plugins_scan_all(&state)
}

#[tauri::command]
fn plugin_expand(
    state: State<'_, AppState>,
    text: String,
    fields: std::collections::BTreeMap<String, String>,
) -> String {
    expand_placeholders(&text, &fields, &plugin_facts(&state))
}

// ─── PolyBuild (step 6) ──────────────────────────────────────────────────────

#[tauri::command]
fn polybuild_script(state: State<'_, AppState>) -> Option<String> {
    let configured = state.settings.lock().unwrap_or_else(|e| e.into_inner())
        .polybuild_path.clone();
    let mut bases = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            bases.push(dir.to_path_buf());
        }
    }
    bases.push(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    toolbox_core::polybuild::find_script(&configured, &bases)
        .map(|p| p.display().to_string())
}

#[tauri::command]
fn polybuild_langs() -> serde_json::Value {
    let mut backends = serde_json::Map::new();
    for lang in toolbox_core::polybuild::PB_LANGS {
        backends.insert(lang.to_string(),
            serde_json::Value::Array(toolbox_core::polybuild::pb_backends(lang)
                .iter().map(|b| json!(b)).collect()));
    }
    json!({ "langs": toolbox_core::polybuild::PB_LANGS, "backends": backends })
}

#[tauri::command]
fn polybuild_detect(path: String) -> String {
    toolbox_core::polybuild::detect_language(&path)
}

#[tauri::command]
async fn polybuild_start(
    state: State<'_, AppState>,
    project: String,
    lang: String,
    backend: String,
    target: String,
    output: String,
    onefile: bool,
    console: bool,
    clean: bool,
    hidden: String,
    adddata: String,
    extra: String,
) -> Result<(), String> {
    if state.pb_log.lock().unwrap_or_else(|e| e.into_inner())
        .iter().any(|l| l == "\u{23f3} building…") {
        return Err("build already running".into());
    }
    let script = {
        let configured = state.settings.lock().unwrap_or_else(|e| e.into_inner())
            .polybuild_path.clone();
        let mut bases = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                bases.push(dir.to_path_buf());
            }
        }
        bases.push(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        toolbox_core::polybuild::find_script(&configured, &bases)
            .ok_or_else(|| "polybuild.py not found".to_string())?
    };
    if project.trim().is_empty() {
        return Err("select a project folder/file".into());
    }
    let hidden_list: Vec<&str> = hidden.split(',').map(|h| h.trim())
        .filter(|h| !h.is_empty()).collect();
    let adddata_list: Vec<&str> = adddata.split(',').map(|a| a.trim())
        .filter(|a| !a.is_empty()).collect();
    let args = toolbox_core::polybuild::build_args(
        &script, project.trim(), &lang, &backend, &target, &output,
        onefile, console, clean, &hidden_list, &adddata_list, &extra);
    {
        let mut log = state.pb_log.lock().unwrap_or_else(|e| e.into_inner());
        log.clear();
        log.push(format!("$ {}\n\n", args.join(" ")));
        log.push("\u{23f3} building…".into());
    }
    state.pb_stop.store(false, std::sync::atomic::Ordering::Relaxed);
    let pb_log = Arc::clone(&state.pb_log);
    let pb_stop = Arc::clone(&state.pb_stop);
    let hist_path = history_path(&state);
    let project_name = project.trim().to_string();
    let lang_tag = if lang == "auto" {
        toolbox_core::polybuild::detect_language(&project_name)
    } else {
        lang.clone()
    };
    tauri::async_runtime::spawn(async move {
        let args2 = args.clone();
        let cwd = std::path::PathBuf::from(&args2[1])
            .parent().map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let log_sink = Arc::clone(&pb_log);
        let result = tauri::async_runtime::spawn_blocking(move || {
            toolbox_core::polybuild::run_build(&args2, &cwd, pb_stop, &mut |line, _class| {
                log_sink.lock().unwrap_or_else(|e| e.into_inner())
                    .push(line.to_string());
            })
        }).await.unwrap_or_else(|e| Err(e.to_string()));
        let (exit, seconds) = match result {
            Ok((code, secs)) => (code, secs),
            Err(e) => (format!("error: {e}"), 0.0),
        };
        {
            let mut log = pb_log.lock().unwrap_or_else(|e| e.into_inner());
            log.retain(|l| l != "\u{23f3} building…");
            log.push(format!("⏱ {seconds:.1} s  ·  exit {exit}"));
        }
        if exit != "killed" {
            let entry = toolbox_core::polybuild::HistoryEntry {
                time: chrono_now_string(),
                lang: lang_tag,
                target,
                exit,
                seconds,
                project: project_name,
            };
            let _ = toolbox_core::polybuild::append_history(&hist_path, entry);
        }
    });
    Ok(())
}

#[tauri::command]
fn polybuild_poll(state: State<'_, AppState>) -> serde_json::Value {
    let mut log = state.pb_log.lock().unwrap_or_else(|e| e.into_inner());
    let text = log.join("\n");
    log.clear();
    json!({ "text": text, "running": log.iter().any(|l| l == "\u{23f3} building…") })
}

#[tauri::command]
fn polybuild_stop(state: State<'_, AppState>) {
    state.pb_stop.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn history_path(state: &AppState) -> PathBuf {
    state.storage.data_dir().join("polybuild_history.json")
}

#[tauri::command]
fn polybuild_history(state: State<'_, AppState>) -> String {
    toolbox_core::polybuild::format_history(&toolbox_core::polybuild::load_history(&history_path(&state)))
}

#[tauri::command]
fn polybuild_history_clear(state: State<'_, AppState>) -> String {
    toolbox_core::polybuild::clear_history(&history_path(&state));
    "no builds yet".into()
}

/// `chrono` is not a dependency — a UTC timestamp in the original's format.
fn chrono_now_string() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    // civil-from-days algorithm (Howard Hinnant) — no external crates.
    let days = (now / 86_400) as i64;
    let secs = (now % 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs % 3600 / 60, secs % 60)
}

// ─── Local LLM (step 6) ──────────────────────────────────────────────────────

const LLM_INSTALL_HELP: &str = r#"llama-cpp-python (in-process engine) is not part of this Rust port.
Use the llama.cpp Server backends instead: Backend = 'llama.cpp Server (running)'
or 'llama.cpp Server (auto-start)' — both need no compiler.
llama.cpp releases: https://github.com/ggml-org/llama.cpp/releases"#;

#[derive(serde::Deserialize, Clone)]
struct LlmParams {
    backend: Option<String>,
    url: Option<String>,
    model: Option<String>,
    ctx: Option<u64>,
    gpu: Option<u64>,
    threads: Option<u64>,
    port: Option<u64>,
    lowram: Option<bool>,
    kv: Option<String>,
    temp: Option<f64>,
    top_p: Option<f64>,
    maxtok: Option<u64>,
    rp: Option<f64>,
    think: Option<bool>,
    system: Option<String>,
    server_bin: Option<String>,
}

fn llm_params(state: &AppState) -> LlmParams {
    let raw = state.settings.lock().unwrap_or_else(|e| e.into_inner())
        .extra.get("llm_params").cloned();
    serde_json::from_value(raw.unwrap_or(json!({}))).unwrap_or(LlmParams {
        backend: None, url: None, model: None, ctx: None, gpu: None, threads: None,
        port: None, lowram: None, kv: None, temp: None, top_p: None, maxtok: None,
        rp: None, think: None, system: None, server_bin: None,
    })
}

#[tauri::command]
fn llm_gguf_info(path: String, lowram: bool, kv: String) -> serde_json::Value {
    let meta = toolbox_core::llm::read_gguf_metadata(Path::new(&path));
    let scan = toolbox_core::llm::scan_gguf_tensors(Path::new(&path));
    let kv_eff = match kv.as_str() {
        "Auto" => if lowram { "q8_0" } else { "f16" },
        other => other,
    };
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let est = toolbox_core::llm::estimate_ram(&meta, &scan, size, lowram, kv_eff);
    json!({
        "name": meta.name, "arch": meta.arch, "quant": meta.quant,
        "ctx": meta.ctx, "layers": meta.layers, "embed": meta.embed,
        "vocab": meta.vocab, "size_label": meta.size_label,
        "file_size": size,
        "experts": scan.experts, "experts_used": scan.experts_used,
        "kv_width": scan.kv_width, "tensor_bytes": scan.tensor_bytes,
        "expert_bytes": scan.expert_bytes,
        "moe": est.moe, "resident": est.resident, "full": est.full,
        "tok_lo": est.tok_lo, "tok_hi": est.tok_hi,
    })
}

#[tauri::command]
async fn llm_ready(state: State<'_, AppState>, url: String) -> Result<String, String> {
    let params = llm_params(&state);
    let base = if url.is_empty() { params.url.unwrap_or_default() } else { url };
    if base.is_empty() {
        return Err("no server URL configured".into());
    }
    match toolbox_core::llm::server_ready(&state.http, &base).await {
        Ok(()) => Ok("ready".into()),
        Err(reason) => Ok(reason),
    }
}

/// Resolve the chat endpoint: running server URL, or auto-start llama-server.
async fn llm_base_url(state: &AppState, params: &LlmParams) -> Result<String, String> {
    llm_base_url_owned(&state.http, params, &state.llm_stop).await
}

async fn llm_base_url_owned(
    client: &reqwest::Client,
    params: &LlmParams,
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<String, String> {
    let backend = params.backend.clone().unwrap_or_else(|| "server".into());
    match backend.as_str() {
        "local" => Err(LLM_INSTALL_HELP.into()),
        "auto" => {
            let model = params.model.clone().unwrap_or_default();
            if model.is_empty() {
                return Err("select a model first".into());
            }
            let binary = params.server_bin.clone().unwrap_or_else(|| "llama-server".into());
            let lowram = params.lowram.unwrap_or(false);
            let kv_sel = params.kv.clone().unwrap_or_else(|| "Auto".into());
            let kv_eff: String = match kv_sel.as_str() {
                "Auto" => if lowram { "q8_0".into() } else { "f16".into() },
                other => other.to_string(),
            };
            let moef = toolbox_core::llm::scan_gguf_tensors(Path::new(&model)).experts > 0;
            let draft = String::new();
            let flags = toolbox_core::llm::lowram_flags(lowram, &kv_eff, moef, &draft);
            toolbox_core::llm::auto_start_server(
                &binary, &model,
                params.ctx.unwrap_or(4096),
                params.gpu.unwrap_or(0),
                params.threads.unwrap_or(4),
                params.port.unwrap_or(8765),
                &flags,
                std::time::Duration::from_secs(120),
                stop,
            ).await
        }
        _ => {
            let base = params.url.clone().unwrap_or_default();
            if base.is_empty() {
                return Err("no server URL configured".into());
            }
            match toolbox_core::llm::server_ready(client, &base).await {
                Ok(()) => Ok(base),
                Err(reason) => Err(format!("server not ready: {reason}")),
            }
        }
    }
}

#[tauri::command]
async fn llm_send(state: State<'_, AppState>, prompt: String, params: serde_json::Value) -> Result<(), String> {
    let parsed: LlmParams = serde_json::from_value(params).unwrap_or_else(|_| llm_params(&state));
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("empty prompt".into());
    }
    state.llm_stop.store(false, std::sync::atomic::Ordering::Relaxed);
    state.llm_done.store(false, std::sync::atomic::Ordering::Relaxed);
    state.llm_stream.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let mut messages = state.llm_messages.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(system) = parsed.system.clone() {
        if !system.trim().is_empty()
            && !messages.iter().any(|m| m.get("role").and_then(|r| r.as_str()) == Some("system")) {
            messages.insert(0, json!({"role": "system", "content": system}));
        }
    }
    messages.push(json!({"role": "user", "content": prompt}));
    let client = state.http.clone();
    let llm_stream = Arc::clone(&state.llm_stream);
    let llm_stream2 = Arc::clone(&state.llm_stream);
    let llm_stop = Arc::clone(&state.llm_stop);
    let llm_done = Arc::clone(&state.llm_done);
    let llm_messages = Arc::clone(&state.llm_messages);
    let server_bin = state.settings.lock().unwrap_or_else(|e| e.into_inner())
        .extra.get("llm_server_bin").and_then(|v| v.as_str()).map(String::from);
    let mut resolved = parsed.clone();
    if resolved.server_bin.is_none() {
        resolved.server_bin = server_bin;
    }
    tauri::async_runtime::spawn(async move {
        let result: Result<String, String> = async {
            let base = llm_base_url_owned(&client, &resolved, &llm_stop).await?;
            let stats = toolbox_core::llm::chat_stream(
                &client, &base, &messages,
                resolved.maxtok.unwrap_or(512).max(16),
                resolved.temp.unwrap_or(0.7).clamp(0.0, 2.0),
                resolved.top_p.unwrap_or(0.9).clamp(0.0, 1.0),
                resolved.rp.unwrap_or(1.1),
                resolved.think.unwrap_or(false),
                &llm_stop,
                move |piece: &str| {
                    llm_stream.lock().unwrap_or_else(|e| e.into_inner())
                        .push(piece.to_string());
                },
            ).await?;
            if !stats.stopped && !stats.answer.trim().is_empty() {
                let mut msgs = llm_messages.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(system) = &resolved.system {
                    if !system.trim().is_empty()
                        && !msgs.iter().any(|m| m.get("role").and_then(|r| r.as_str()) == Some("system")) {
                        msgs.insert(0, json!({"role": "system", "content": system}));
                    }
                }
                msgs.push(json!({"role": "assistant", "content": stats.answer}));
            }
            Ok(stats_answer_note(&stats, &resolved))
        }.await;
        match result {
            Ok(note) => {
                llm_stream2.lock().unwrap_or_else(|e| e.into_inner())
                    .push(format!("\n{note}"));
            }
            Err(err) => {
                llm_stream2.lock().unwrap_or_else(|e| e.into_inner())
                    .push(format!("\n✗ {err}"));
            }
        }
        llm_done.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    Ok(())
}

/// Small completion note appended to the stream (the original shows live
/// token counts in a status label; the port reports them once at the end).
fn stats_answer_note(stats: &toolbox_core::llm::ChatStats, _params: &LlmParams) -> String {
    if stats.stopped {
        format!("⏹ stopped · {} tokens", stats.tokens)
    } else if stats.tokens > 0 {
        format!("✓ {} tokens", stats.tokens)
    } else {
        String::new()
    }
}

#[tauri::command]
fn llm_poll(state: State<'_, AppState>) -> serde_json::Value {
    let mut stream = state.llm_stream.lock().unwrap_or_else(|e| e.into_inner());
    let text = stream.join("");
    stream.clear();
    json!({
        "text": text,
        "done": state.llm_done.load(std::sync::atomic::Ordering::Relaxed),
    })
}

#[tauri::command]
fn llm_stop(state: State<'_, AppState>) {
    state.llm_stop.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
fn llm_new_chat(state: State<'_, AppState>) {
    state.llm_messages.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// One agent step: ask the model, parse a `<tool_call>` block, execute the
/// tool and return both — the frontend keeps stepping until the answer is final.
#[tauri::command]
async fn llm_agent_step(
    state: State<'_, AppState>,
    task: String,
    allow_web: bool,
    allow_files: bool,
    allow_run: bool,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let parsed: LlmParams = serde_json::from_value(params).unwrap_or_else(|_| llm_params(&state));
    let base = llm_base_url(&state, &parsed).await?;
    let protected = vec![state.storage.settings_path(),
        state.storage.data_dir().join("vaults")];
    let messages = agent_messages(&state, &task, &parsed);
    let stats = toolbox_core::llm::chat_stream(
        &state.http, &base, &messages,
        parsed.maxtok.unwrap_or(1024).max(16),
        parsed.temp.unwrap_or(0.7).clamp(0.0, 2.0),
        parsed.top_p.unwrap_or(0.9).clamp(0.0, 1.0),
        parsed.rp.unwrap_or(1.1),
        false,
        &state.llm_stop,
        |_piece: &str| {},
    ).await?;
    let text = stats.answer.clone();
    let Some((name, args, err, _call)) = toolbox_core::llm::parse_tool_call(&text) else {
        // No tool call: the answer is final — remember it in the session.
        state.llm_messages.lock().unwrap_or_else(|e| e.into_inner())
            .push(json!({"role": "user", "content": task}));
        state.llm_messages.lock().unwrap_or_else(|e| e.into_inner())
            .push(json!({"role": "assistant", "content": text}));
        return Ok(json!({ "text": text, "tool": "", "result": "" }));
    };
    if !err.is_empty() {
        return Ok(json!({ "text": text, "tool": "?", "result": err }));
    }
    let result = execute_agent_tool(&state.http, &name, &args,
        allow_web, allow_files, allow_run, &protected).await;
    let result = match result {
        Ok(text) => text,
        Err(e) => format!("error: {e}"),
    };
    {
        let mut msgs = state.llm_messages.lock().unwrap_or_else(|e| e.into_inner());
        msgs.push(json!({"role": "user", "content": task}));
        msgs.push(json!({"role": "assistant", "content": text}));
        msgs.push(json!({"role": "user", "content":
            format!("tool {name} returned:\n{result}\n\nContinue, or answer without a tool call when done.")}));
    }
    Ok(json!({ "text": text, "tool": name, "result": result }))
}

fn agent_messages(state: &AppState, task: &str, params: &LlmParams) -> Vec<serde_json::Value> {
    let mut msgs: Vec<serde_json::Value> = Vec::new();
    let system = params.system.clone().unwrap_or_default();
    let mut sys = String::new();
    if !system.trim().is_empty() {
        sys.push_str(&system);
        sys.push_str("\n\n");
    }
    sys.push_str(r#"You are an agent. Use tools by replying with a <tool_call> block containing JSON like {"name": ..., "arguments": {...}}. Available tools: web_search(query), web_fetch(url), read_file(path, offset), write_file(path, content, append), list_dir(path), run_command(command). Answer without a tool call when the task is done."#);
    msgs.push(json!({"role": "system", "content": sys}));
    for m in state.llm_messages.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        msgs.push(m.clone());
    }
    msgs.push(json!({"role": "user", "content": task}));
    msgs
}

async fn execute_agent_tool(
    client: &reqwest::Client,
    name: &str,
    args: &serde_json::Value,
    allow_web: bool,
    allow_files: bool,
    allow_run: bool,
    protected: &[PathBuf],
) -> Result<String, String> {
    let arg_str = |key: &str| args.get(key).and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_default();
    match name {
        "web_search" if allow_web => {
            let n = args.get("n").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
            toolbox_core::llm::agent_web_search(client, &arg_str("query"), n).await
        }
        "web_fetch" if allow_web => {
            toolbox_core::llm::agent_web_fetch(client, &arg_str("url")).await
        }
        "read_file" if allow_files => {
            let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
            toolbox_core::llm::agent_read_file(&arg_str("path"), offset, protected)
        }
        "write_file" if allow_files => {
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let append = args.get("append").and_then(|v| v.as_bool()).unwrap_or(false);
            toolbox_core::llm::agent_write_file(&arg_str("path"), content, append, protected)
        }
        "list_dir" if allow_files => {
            toolbox_core::llm::agent_list_dir(&arg_str("path"), protected)
        }
        "run_command" if allow_run => {
            let timeout = args.get("timeout").and_then(|v| v.as_u64()).unwrap_or(60);
            toolbox_core::llm::agent_run_command(&arg_str("command"), timeout)
        }
        other => Err(if allow_web || allow_files || allow_run {
            format!("unknown or disabled tool: {other}")
        } else {
            "all tool groups are disabled".into()
        }),
    }
}

// ─── Productivity tools ──────────────────────────────────────────────────────

#[tauri::command]
fn todo_list(state: State<'_, AppState>) -> Vec<Task> {
    state.tasks.list()
}

#[tauri::command]
fn todo_add(state: State<'_, AppState>, text: String, priority: String) -> Result<Vec<Task>, String> {
    state.tasks.add(&text, &priority)
}

#[tauri::command]
fn todo_toggle(state: State<'_, AppState>, index: usize) -> Result<Vec<Task>, String> {
    state.tasks.toggle(index)
}

#[tauri::command]
fn todo_remove(state: State<'_, AppState>, index: usize) -> Result<Vec<Task>, String> {
    state.tasks.remove(index)
}

#[tauri::command]
fn todo_clear_done(state: State<'_, AppState>) -> Result<Vec<Task>, String> {
    state.tasks.clear_done()
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    let fp = std::path::Path::new(&path);
    if !fp.is_file() {
        return Err(format!("not a file: {path}"));
    }
    let bytes = std::fs::read(fp).map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("file too large for the notes editor (max 8 MB)".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[tauri::command]
fn save_qr_png(state: State<'_, AppState>, base64_png: String) -> Result<String, String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64_png.trim())
        .map_err(|e| format!("bad png data: {e}"))?;
    let dir = state.storage.data_dir().join("exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let path = dir.join(format!("qr_{stamp}.png"));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
fn notes_get(state: State<'_, AppState>) -> String {
    state.notes.load()
}

#[tauri::command]
fn notes_save(state: State<'_, AppState>, text: String) -> Result<String, String> {
    state.notes.save(&text)
}

#[tauri::command]
fn backup_export(state: State<'_, AppState>) -> Result<String, String> {
    let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let backup = Backup::new(state.storage.data_dir());
    backup.export(&settings, &state.tasks.list(), &state.notes.load())
}

#[tauri::command]
fn backup_import(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let backup = Backup::new(state.storage.data_dir());
    let mut settings = state.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let report = backup.import(&path, &mut settings, &state.tasks, &state.notes)?;
    // Persist the merged settings (the original saved them the same way).
    state.storage.save_settings(&settings)?;
    Ok(report)
}

#[tauri::command]
fn backup_files(state: State<'_, AppState>) -> Vec<BackupFileInfo> {
    Backup::new(state.storage.data_dir()).local_files()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let (data_dir, portable) = resolve_data_dir(app.handle())?;
            std::fs::create_dir_all(&data_dir)?;
            let storage = Storage::new(data_dir);
            let settings = storage.load_settings();
            let monitor = Monitor::new(storage.data_dir().to_path_buf())?;
            let vault = VaultSession {
                store: VaultStore::new(storage.data_dir()),
                name: String::new(),
                password: String::new(),
                entries: Vec::new(),
                unlocked: false,
            };
            app.manage(AppState {
                tasks: TasksStore::new(storage.data_dir()),
                notes: NotesStore::new(storage.data_dir()),
                http: net::build_client(),
                ports_stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                ai_history: Mutex::new(Vec::new()),
                pb_log: std::sync::Arc::new(Mutex::new(Vec::new())),
                pb_stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                llm_stream: std::sync::Arc::new(Mutex::new(Vec::new())),
                llm_done: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                llm_stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                llm_messages: std::sync::Arc::new(Mutex::new(Vec::new())),
                storage,
                settings: Mutex::new(settings),
                monitor: Mutex::new(monitor),
                vault: Mutex::new(vault),
                portable,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_tools,
            get_settings,
            update_settings,
            toggle_favorite,
            open_tool,
            system_snapshot,
            app_info,
            system_report,
            list_processes,
            kill_process,
            network_info,
            public_ip,
            ping,
            dns_lookup,
            http_headers,
            timezone_list,
            tz_convert,
            organize,
            removable_drives,
            find_dupes,
            delete_dupes,
            bulk_rename,
            split_file,
            merge_parts,
            checksum_report,
            zip_compress,
            zip_extract,
            base64_encode_file,
            base64_decode_file,
            csv_to_json,
            json_to_csv,
            count_text,
            transform_text,
            diff_texts,
            encode_text,
            decode_text,
            json_action,
            regex_test,
            regex_replace,
            analyze_url,
            generate_passwords,
            hash_text,
            generate_uuids,
            vault_list,
            vault_new,
            vault_unlock,
            vault_lock,
            vault_add_entry,
            vault_update_entry,
            vault_delete_entry,
            vault_change_password,
            vault_delete,
            fake_output,
            pick_items,
            shuffle_items,
            dice,
            coin,
            lorem,
            color_convert,
            palette_generate,
            qr_generate,
            image_process,
            calc_eval,
            units_convert,
            date_diff,
            timestamp_convert,
            todo_list,
            todo_add,
            todo_toggle,
            todo_remove,
            todo_clear_done,
            notes_get,
            notes_save,
            backup_export,
            backup_import,
            backup_files,
            read_text_file,
            save_qr_png,
            ports_scan,
            ports_stop,
            http_send,
            weather_fetch,
            currency_fetch,
            translate_fetch,
            geoip_fetch,
            github_fetch,
            crypto_fetch,
            news_fetch,
            shorten_fetch,
            fun_fetch,
            ai_ask,
            ai_new_chat,
            dictionary_fetch,
            countries_fetch,
            holidays_fetch,
            wiki_fetch,
            books_fetch,
            iss_fetch,
            plugins_list,
            plugin_expand,
            polybuild_script,
            polybuild_langs,
            polybuild_detect,
            polybuild_start,
            polybuild_poll,
            polybuild_stop,
            polybuild_history,
            polybuild_history_clear,
            llm_gguf_info,
            llm_ready,
            llm_send,
            llm_poll,
            llm_stop,
            llm_new_chat,
            llm_agent_step,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ultimate Toolbox");
}
