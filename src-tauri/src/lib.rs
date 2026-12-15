mod ai;
#[cfg(target_os = "linux")]
mod cleanmic;
mod cli;
mod follow;
mod gamepad;
mod hotkeys;
mod import;
#[cfg(target_os = "macos")]
mod macos;
mod models;
mod prompter;
mod recorder;
mod remote;
mod state;
mod store;
mod updater;
mod voice;

use state::AppState;
use store::{Script, ScriptMeta, Store};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    format!("{e:#}")
}

/// TLS settings for every HTTPS request made with ureq. Reko builds ureq
/// with native-tls only (see Cargo.toml), but ureq asks for rustls unless
/// told otherwise, and then fails every https:// request with "provider is
/// Rustls but feature is not enabled".
pub(crate) fn tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build()
}

/// Run a named action from a hotkey, the tray or the command line.
/// Window-level actions are handled here; scrolling ones go to the prompter.
pub fn dispatch(app: &AppHandle, action: &str) {
    match action {
        "visibility" => prompter::toggle_visibility(app),
        "lock" => prompter::toggle_locked(app),
        "close" => prompter::close(app),
        "show-main" => show_main(app),
        "record" => recorder::toggle(app),
        "recorder" => {
            let _ = recorder::open(app);
        }
        "check-updates" => {
            show_main(app);
            let _ = app.emit_to("main", "reko:main-action", "check-updates");
        }
        "remote" => {
            show_main(app);
            let _ = app.emit_to("main", "reko:show-remote", ());
        }
        a if a.starts_with("main:") => {
            show_main(app);
            let _ = app.emit_to("main", "reko:main-action", &a[5..]);
        }
        _ => {
            if prompter::window(app).is_none() {
                if action == "toggle" {
                    prompter::toggle_visibility(app);
                }
                return;
            }
            let _ = app.emit_to(prompter::LABEL, "reko:action", action);
        }
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn handle_args(app: &AppHandle, args: &[String]) {
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    if let Some(action) = value("--action") {
        dispatch(app, action);
    } else if let Some(id) = value("--prompt") {
        // `reko script open <script>`
        match prompter::open(app, id.clone()) {
            Ok(()) => {
                let _ = app.emit_to("main", "reko:select", id);
            }
            Err(e) => log::warn!("opening the prompter: {e}"),
        }
    } else {
        show_main(app);
    }
}

/// Scripts can be changed from outside the app, by the `reko script`
/// commands. Notice those changes and show them: the library list, the
/// editor, and the prompter if it has that script up.
fn watch_library(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut version = state.store.data_version().unwrap_or(0);
        let mut stamps = state.store.stamps().unwrap_or_default();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let (Ok(v), Ok(now)) = (state.store.data_version(), state.store.stamps()) else { continue };
            if v != version {
                let changed: Vec<&String> = now.iter().filter(|(id, t)| stamps.get(*id) != Some(*t)).map(|(id, _)| id).collect();
                let removed: Vec<&String> = stamps.keys().filter(|id| !now.contains_key(*id)).collect();
                if !changed.is_empty() || !removed.is_empty() {
                    let _ = app.emit_to("main", "reko:library-changed", serde_json::json!({ "changed": changed, "removed": removed }));
                }
                let current = state.current.lock().clone();
                if let Some(cur) = current {
                    if removed.contains(&&cur) {
                        prompter::close(&app);
                    } else if changed.contains(&&cur) {
                        let _ = app.emit_to(prompter::LABEL, "reko:script-updated", &cur);
                    }
                }
            }
            version = v;
            stamps = now;
        }
    });
}

// ---- commands -------------------------------------------------------------

#[tauri::command]
fn list_scripts(state: tauri::State<AppState>) -> CmdResult<Vec<ScriptMeta>> {
    state.store.list().map_err(err)
}

#[tauri::command]
fn get_script(state: tauri::State<AppState>, id: String) -> CmdResult<Option<Script>> {
    state.store.get(&id).map_err(err)
}

#[tauri::command]
fn create_script(state: tauri::State<AppState>, title: String, body: String) -> CmdResult<Script> {
    state.store.create(&title, &body).map_err(err)
}

#[tauri::command]
fn update_script(app: AppHandle, state: tauri::State<AppState>, id: String, title: String, body: String) -> CmdResult<i64> {
    let t = state.store.update(&id, &title, &body).map_err(err)?;
    let _ = app.emit_to(prompter::LABEL, "reko:script-updated", &id);
    Ok(t)
}

#[tauri::command]
fn delete_script(app: AppHandle, state: tauri::State<AppState>, id: String) -> CmdResult<()> {
    state.store.delete(&id).map_err(err)?;
    if state.current.lock().as_deref() == Some(id.as_str()) {
        prompter::close(&app);
    }
    Ok(())
}

#[tauri::command]
fn get_setting(state: tauri::State<AppState>, key: String) -> CmdResult<Option<String>> {
    state.store.get_kv(&format!("setting:{key}")).map_err(err)
}

#[tauri::command]
fn set_setting(state: tauri::State<AppState>, key: String, value: String) -> CmdResult<()> {
    state.store.set_kv(&format!("setting:{key}"), &value).map_err(err)
}

#[tauri::command]
fn open_prompter(app: AppHandle, id: String) -> CmdResult<()> {
    prompter::open(&app, id).map_err(err)
}

#[tauri::command]
fn current_script(state: tauri::State<AppState>) -> Option<String> {
    state.current.lock().clone()
}

#[tauri::command]
fn prompter_open(app: AppHandle) -> bool {
    prompter::window(&app).is_some()
}

#[tauri::command]
fn run_action(app: AppHandle, action: String) {
    dispatch(&app, &action);
}

#[tauri::command]
fn set_locked(app: AppHandle, locked: bool) -> CmdResult<()> {
    prompter::set_locked(&app, locked).map_err(err)
}

#[tauri::command]
fn is_locked(state: tauri::State<AppState>) -> bool {
    *state.locked.lock()
}

#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<prompter::MonitorInfo> {
    prompter::monitors(&app)
}

#[tauri::command]
fn prompter_to_monitor(app: AppHandle, index: usize, fullscreen: bool) -> CmdResult<()> {
    prompter::to_monitor(&app, index, fullscreen).map_err(err)
}

#[tauri::command]
fn snap_to_camera(app: AppHandle) -> CmdResult<()> {
    prompter::snap_to_camera(&app).map_err(err)
}

#[tauri::command]
fn hotkey_info(app: AppHandle) -> hotkeys::HotkeyInfo {
    hotkeys::info(&app)
}

#[tauri::command]
fn set_hotkeys(app: AppHandle, state: tauri::State<AppState>, bindings: hotkeys::Bindings) -> CmdResult<hotkeys::HotkeyInfo> {
    state.store.set_kv("hotkeys", &serde_json::to_string(&bindings).map_err(err)?).map_err(err)?;
    hotkeys::apply(&app);
    Ok(hotkeys::info(&app))
}

#[tauri::command]
fn install_gnome_hotkeys(app: AppHandle) -> CmdResult<hotkeys::HotkeyInfo> {
    hotkeys::gnome_install(&hotkeys::load(&app)).map_err(err)?;
    Ok(hotkeys::info(&app))
}

#[tauri::command]
fn remove_gnome_hotkeys(app: AppHandle) -> CmdResult<hotkeys::HotkeyInfo> {
    hotkeys::gnome_remove().map_err(err)?;
    Ok(hotkeys::info(&app))
}

#[tauri::command]
fn read_text_file(path: String) -> CmdResult<String> {
    let bytes = std::fs::read(&path).map_err(err)?;
    if bytes.len() > 5 * 1024 * 1024 {
        return Err("That file is over 5 MB, which is too big for a script.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

#[tauri::command]
fn write_text_file(path: String, contents: String) -> CmdResult<()> {
    std::fs::write(&path, contents).map_err(err)
}

#[tauri::command]
fn list_models() -> Vec<models::ModelInfo> {
    models::list()
}

#[tauri::command]
async fn install_model(app: AppHandle, id: String) -> CmdResult<Vec<models::ModelInfo>> {
    {
        let state = app.state::<AppState>();
        let mut d = state.downloading.lock();
        if d.is_some() {
            return Err("Another download is running.".into());
        }
        *d = Some(id.clone());
    }
    let a = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || models::install(&a, &id)).await;
    *app.state::<AppState>().downloading.lock() = None;
    res.map_err(err)?.map_err(err)?;
    Ok(models::list())
}

#[tauri::command]
fn cancel_download() {
    models::cancel();
}

#[tauri::command]
fn remove_model(id: String) -> CmdResult<Vec<models::ModelInfo>> {
    models::remove(&id).map_err(err)?;
    Ok(models::list())
}

#[tauri::command]
fn list_inputs() -> Vec<voice::InputDevice> {
    voice::input_devices()
}

#[tauri::command]
async fn start_voice(app: AppHandle, opts: voice::StartOptions) -> CmdResult<()> {
    if let Some(old) = app.state::<AppState>().voice.lock().take() {
        old.stop();
    }
    let a = app.clone();
    let session = tauri::async_runtime::spawn_blocking(move || voice::start(a, opts)).await.map_err(err)?.map_err(err)?;
    *app.state::<AppState>().voice.lock() = Some(session);
    Ok(())
}

#[tauri::command]
fn stop_voice(state: tauri::State<AppState>) {
    if let Some(s) = state.voice.lock().take() {
        s.stop();
    }
}

#[tauri::command]
fn voice_set_word(state: tauri::State<AppState>, word: usize) {
    if let Some(s) = state.voice.lock().as_ref() {
        s.set_word(word);
    }
}

#[tauri::command]
fn capture_info(app: AppHandle) -> serde_json::Value {
    serde_json::json!({ "support": prompter::capture_support(), "enabled": prompter::capture_protection(&app) })
}

#[tauri::command]
fn set_capture_protection(app: AppHandle, enabled: bool) -> CmdResult<()> {
    prompter::set_capture_protection(&app, enabled).map_err(err)
}

// Async so the macOS notch lookup can hop to the main thread without blocking it.
#[tauri::command]
async fn dock_top(app: AppHandle, enabled: bool) -> CmdResult<prompter::DockInfo> {
    prompter::dock_top(&app, enabled).map_err(err)
}

#[tauri::command]
async fn remote_start(app: AppHandle) -> CmdResult<remote::RemoteInfo> {
    if let Some(r) = app.state::<AppState>().remote.lock().as_ref() {
        return Ok(r.info());
    }
    let r = remote::start(app.clone()).await.map_err(err)?;
    let info = r.info();
    *app.state::<AppState>().remote.lock() = Some(r);
    Ok(info)
}

#[tauri::command]
fn remote_stop(app: AppHandle) {
    if let Some(r) = app.state::<AppState>().remote.lock().take() {
        r.stop(&app);
    }
}

#[tauri::command]
fn remote_info(state: tauri::State<AppState>) -> remote::RemoteInfo {
    state.remote.lock().as_ref().map(|r| r.info()).unwrap_or(remote::RemoteInfo { running: false, url: None, qr_svg: None, clients: 0 })
}

#[tauri::command]
fn import_file(path: String) -> CmdResult<import::Imported> {
    import::import_file(std::path::Path::new(&path)).map_err(err)
}

#[tauri::command]
fn import_extensions() -> Vec<&'static str> {
    import::EXTENSIONS.to_vec()
}

#[tauri::command]
fn save_rehearsal(app: AppHandle, id: String, script_id: String, started: i64, data: serde_json::Value) -> CmdResult<()> {
    app.state::<AppState>().store.save_rehearsal(&id, &script_id, started, &data).map_err(err)?;
    let _ = app.emit("reko:rehearsal-saved", script_id);
    Ok(())
}

#[tauri::command]
fn list_rehearsals(state: tauri::State<AppState>, script_id: String) -> CmdResult<Vec<serde_json::Value>> {
    state.store.list_rehearsals(&script_id).map_err(err)
}

#[tauri::command]
fn delete_rehearsal(state: tauri::State<AppState>, id: String) -> CmdResult<()> {
    state.store.delete_rehearsal(&id).map_err(err)
}

#[tauri::command]
fn ai_models() -> Vec<serde_json::Value> {
    ai::MODELS.iter().map(|(id, name, note)| serde_json::json!({ "id": id, "name": name, "note": note })).collect()
}

#[tauri::command]
async fn ai_key_status() -> ai::KeyStatus {
    tauri::async_runtime::spawn_blocking(ai::key_status).await.unwrap_or(ai::KeyStatus { set: false, hint: None, storage: None })
}

#[tauri::command]
async fn ai_set_key(key: String) -> CmdResult<ai::KeyStatus> {
    tauri::async_runtime::spawn_blocking(move || ai::set_key(&key)).await.map_err(err)?.map_err(err)
}

#[tauri::command]
async fn ai_clear_key() {
    let _ = tauri::async_runtime::spawn_blocking(ai::clear_key).await;
}

#[tauri::command]
async fn ai_test(model: Option<String>) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || ai::test_key(model)).await.map_err(err)?.map_err(err)
}

/// Starts a rewrite in the background. Text arrives as `reko:ai-delta`, then
/// `reko:ai-done` or `reko:ai-error`.
#[tauri::command]
fn ai_run(app: AppHandle, request: ai::Request) {
    std::thread::spawn(move || {
        let id = request.id.clone();
        match ai::run(&app, request) {
            Ok(done) => {
                let _ = app.emit("reko:ai-done", done);
            }
            Err(e) => {
                let _ = app.emit("reko:ai-error", serde_json::json!({ "id": id, "message": e.to_string() }));
            }
        }
    });
}

#[tauri::command]
fn ai_cancel(id: String) {
    ai::cancel(&id);
}

#[tauri::command]
fn gamepads() -> Vec<String> {
    gamepad::connected()
}

#[tauri::command]
fn platform_info() -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "gnomeWayland": hotkeys::is_gnome_wayland(),
    })
}

// ---- recording --------------------------------------------------------------

#[tauri::command]
fn rec_open(app: AppHandle) -> CmdResult<()> {
    recorder::open(&app).map_err(err)
}

#[tauri::command]
fn rec_begin(state: tauri::State<AppState>, name: String, ext: String) -> CmdResult<recorder::Started> {
    state.recordings.begin(&name, &ext).map_err(err)
}

/// An image named in a script's `[picture: ...]` line, for the prompter to show.
/// Only image files are read, and nothing over 40 MB.
#[tauri::command]
fn read_picture(path: String) -> CmdResult<tauri::ipc::Response> {
    let path = match path.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().ok_or("no home folder")?.join(rest),
        None => std::path::PathBuf::from(&path),
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "bmp") {
        return Err(format!("{} is not an image file", path.display()));
    }
    let meta = std::fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > 40 * 1024 * 1024 {
        return Err(format!("{} is too large to show", path.display()));
    }
    std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| format!("{}: {e}", path.display()))
}

/// One encoded chunk, sent as raw bytes with the recording id in a header.
#[tauri::command]
fn rec_chunk(state: tauri::State<AppState>, request: tauri::ipc::Request<'_>) -> CmdResult<()> {
    let id = request
        .headers()
        .get("x-rec-id")
        .and_then(|v| v.to_str().ok())
        .ok_or("missing recording id")?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected raw bytes".into());
    };
    state.recordings.write(id, bytes).map_err(err)
}

#[tauri::command]
fn rec_end(app: AppHandle, state: tauri::State<AppState>, id: String) -> CmdResult<recorder::Finished> {
    let done = state.recordings.end(&id).map_err(err)?;
    let _ = app.emit("reko:rec-saved", &done.path);
    Ok(done)
}

#[tauri::command]
fn rec_discard(state: tauri::State<AppState>, id: String) {
    state.recordings.discard(&id);
}

/// Linux: start the hum-free virtual microphone and return its device label.
/// None elsewhere (the recorder filters in Web Audio there) or if PipeWire
/// can't run it.
#[tauri::command]
async fn clean_mic_start() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        match tauri::async_runtime::spawn_blocking(cleanmic::start).await {
            Ok(Ok(label)) => return Some(label.to_string()),
            Ok(Err(e)) => log::info!("hum filter unavailable: {e:#}"),
            Err(e) => log::warn!("hum filter: {e}"),
        }
    }
    None
}

#[tauri::command]
fn clean_mic_stop() {
    #[cfg(target_os = "linux")]
    cleanmic::stop();
}

#[tauri::command]
fn rec_folder() -> String {
    recorder::folder().to_string_lossy().into_owned()
}

#[tauri::command]
fn open_path(path: String) -> CmdResult<()> {
    recorder::open_path(&path).map_err(err)
}

#[tauri::command]
fn reveal_path(path: String) -> CmdResult<()> {
    recorder::reveal(&path).map_err(err)
}

#[tauri::command]
fn delete_recording(path: String) -> CmdResult<()> {
    // Only files Reko made, in its own folder.
    let p = std::path::Path::new(&path);
    if p.parent() != Some(recorder::folder().as_path()) {
        return Err("not a Reko recording".into());
    }
    std::fs::remove_file(p).map_err(err)
}

// ---- updates ----------------------------------------------------------------

#[tauri::command]
async fn update_check(app: AppHandle) -> CmdResult<Option<updater::UpdateInfo>> {
    updater::check(&app).await.map_err(err)
}

#[tauri::command]
async fn update_install(app: AppHandle) -> CmdResult<()> {
    updater::install(&app).await.map_err(err)
}

#[tauri::command]
fn update_auto(app: AppHandle, on: Option<bool>) -> CmdResult<bool> {
    if let Some(on) = on {
        updater::set_auto(&app, on).map_err(err)?;
    }
    Ok(updater::auto_enabled(&app))
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Open the release page in the browser (the only URL this opens).
#[tauri::command]
fn open_releases() -> CmdResult<()> {
    #[cfg(target_os = "linux")]
    let r = std::process::Command::new("xdg-open").arg(updater::RELEASES).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(updater::RELEASES).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", updater::RELEASES]).spawn();
    r.map(|_| ()).map_err(err)
}

// ---- app ------------------------------------------------------------------

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "show-main", "Open Reko", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Play / pause", true, None::<&str>)?;
    let vis = MenuItem::with_id(app, "visibility", "Show / hide prompter", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock / unlock prompter", true, None::<&str>)?;
    let close = MenuItem::with_id(app, "close", "Close prompter", true, None::<&str>)?;
    let remote = MenuItem::with_id(app, "remote", "Phone remote…", true, None::<&str>)?;
    let record = MenuItem::with_id(app, "recorder", "Record…", true, None::<&str>)?;
    let updates = MenuItem::with_id(app, "check-updates", "Check for updates…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Reko", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &record, &remote, &sep, &toggle, &vis, &lock, &close, &sep2, &updates, &quit])?;
    TrayIconBuilder::with_id("reko")
        .icon(app.default_window_icon().cloned().expect("icon"))
        .tooltip("Reko")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "quit" => {
                prompter::save_geometry(app);
                app.exit(0);
            }
            other => dispatch(app, other),
        })
        .build(app)?;
    Ok(())
}

/// `reko script …`: the script library from the terminal. Returns the exit code.
pub fn script_cli(args: &[String]) -> i32 {
    cli::run(args)
}

/// `reko --install-model <id>`
pub fn install_model_cli(id: &str) -> anyhow::Result<()> {
    models::install_with(id, &|r, t, stage| eprint!("\r{stage} {:.1}/{:.1} MB   ", r as f64 / 1e6, t as f64 / 1e6))?;
    eprintln!("\ninstalled {id}: {}", models::installed(id));
    Ok(())
}

pub fn gate_test(wav: &str) -> anyhow::Result<()> {
    voice::gate_test(wav)
}

/// Print what importing a document produces (for checking import by hand).
pub fn import_test(path: &str) -> anyhow::Result<String> {
    let imp = import::import_file(std::path::Path::new(path))?;
    Ok(format!("title: {}\n---\n{}", imp.title, imp.body))
}

/// Run one AI rewrite from the command line, printing text as it streams.
/// Reads the key from ANTHROPIC_API_KEY so it never touches the keychain.
pub fn ai_cli(task: &str, path: &str, model: Option<String>) -> anyhow::Result<()> {
    use std::io::Write;
    let key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| anyhow::anyhow!("set ANTHROPIC_API_KEY"))?;
    let text = std::fs::read_to_string(path)?;
    let req = ai::Request { id: "cli".into(), task: task.into(), text, context: None, instruction: None, target_words: None, model };
    let done = ai::run_with(&key, req, &|t| {
        print!("{t}");
        let _ = std::io::stdout().flush();
    })?;
    eprintln!("\n[stop: {}, model: {}, tokens in/out: {}/{}]", done.stop_reason, done.model, done.input_tokens, done.output_tokens);
    Ok(())
}

pub fn mic_test(secs: u64) -> anyhow::Result<()> {
    voice::mic_test(secs)
}

/// `reko --voice-test <model id> <file.wav> [script text]`
pub fn voice_test(args: &[String]) -> anyhow::Result<()> {
    let model = args.first().ok_or_else(|| anyhow::anyhow!("model id"))?;
    let wav = args.get(1).ok_or_else(|| anyhow::anyhow!("wav file"))?;
    voice::file_test(model, wav, args.get(2).map(String::as_str))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// The web engine records camera video through GStreamer, which prefers the
/// GPU's VA-API H.264 encoder. On Intel graphics (iHD driver) that encoder
/// produces nothing at most sizes, 720p webcams included, so recordings come
/// out empty. Rank it below the software encoders (x264, OpenH264). This has
/// to happen before the web engine starts its first process, which inherits
/// the environment.
#[cfg(target_os = "linux")]
fn avoid_broken_encoders() {
    const DEMOTE: &str = "vaapih264enc:0";
    let ranks = match std::env::var("GST_PLUGIN_FEATURE_RANK") {
        Ok(v) if v.contains("vaapih264enc") => return, // the user decided
        Ok(v) if !v.trim().is_empty() => format!("{v},{DEMOTE}"),
        _ => DEMOTE.to_string(),
    };
    std::env::set_var("GST_PLUGIN_FEATURE_RANK", ranks);
}

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    #[cfg(target_os = "linux")]
    avoid_broken_encoders();
    let store = Store::open().expect("opening the Reko library");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| handle_args(app, &args)))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::new(store))
        .setup(|app| {
            let handle = app.handle().clone();
            build_tray(&handle)?;
            if let Some(main) = handle.get_webview_window("main") {
                // Same XWayland quirk as the prompter: re-apply the initial size.
                let m = main.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    let _ = m.set_size(tauri::LogicalSize::new(1180.0, 760.0));
                    let _ = m.center();
                });
            }
            hotkeys::apply(&handle);
            gamepad::spawn(handle.clone());
            updater::spawn_auto_check(handle.clone());
            watch_library(handle.clone());
            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--action" || a == "--prompt") {
                handle_args(&handle, &args);
            }
            Ok(())
        })
        .on_window_event(|win, ev| {
            // Closing the library keeps Reko in the tray so hotkeys keep working.
            if win.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = ev {
                    api.prevent_close();
                    let _ = win.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            read_picture,
            list_scripts,
            get_script,
            create_script,
            update_script,
            delete_script,
            get_setting,
            set_setting,
            open_prompter,
            rec_open,
            rec_begin,
            rec_chunk,
            rec_end,
            rec_discard,
            clean_mic_start,
            clean_mic_stop,
            rec_folder,
            open_path,
            reveal_path,
            delete_recording,
            update_check,
            update_install,
            update_auto,
            app_version,
            open_releases,
            current_script,
            prompter_open,
            run_action,
            set_locked,
            is_locked,
            list_monitors,
            prompter_to_monitor,
            snap_to_camera,
            hotkey_info,
            set_hotkeys,
            install_gnome_hotkeys,
            remove_gnome_hotkeys,
            read_text_file,
            write_text_file,
            platform_info,
            list_models,
            install_model,
            cancel_download,
            remove_model,
            list_inputs,
            start_voice,
            stop_voice,
            voice_set_word,
            capture_info,
            set_capture_protection,
            dock_top,
            remote_start,
            remote_stop,
            remote_info,
            gamepads,
            import_file,
            import_extensions,
            save_rehearsal,
            list_rehearsals,
            delete_rehearsal,
            ai_models,
            ai_key_status,
            ai_set_key,
            ai_clear_key,
            ai_test,
            ai_run,
            ai_cancel,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Reko")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                #[cfg(target_os = "linux")]
                cleanmic::stop();
            }
        });
}
