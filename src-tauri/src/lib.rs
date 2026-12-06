mod audio;
mod modkey;
mod openrouter;
mod paste;
mod permissions;
mod settings;

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use settings::{HistoryItem, LocalConfig, Settings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const TRAY_ICON: &[u8] = include_bytes!("../icons/tray.png");
const TRAY_ICON_REC: &[u8] = include_bytes!("../icons/tray-recording.png");

enum Cmd {
    Toggle,
    Start,
    Stop,
    Cancel,
}

struct AppState {
    settings: Mutex<Settings>,
    local: Mutex<LocalConfig>,
    settings_mtime: Mutex<Option<SystemTime>>,
    recording: Mutex<Option<audio::Recording>>,
    session: AtomicU64,
    pending: AtomicUsize,
    history: Mutex<Vec<HistoryItem>>,
    hotkey_error: Mutex<Option<String>>,
    cmd_tx: Mutex<mpsc::Sender<Cmd>>,
    last_toggle: Mutex<Option<Instant>>,
    update: Mutex<Option<UpdateInfo>>,
    update_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

impl AppState {
    fn settings(&self) -> Settings {
        self.settings.lock().clone()
    }
    fn send(&self, cmd: Cmd) {
        let _ = self.cmd_tx.lock().send(cmd);
    }
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

// ---------------------------------------------------------------------------
// Overlay + tray feedback
// ---------------------------------------------------------------------------

fn overlay_status(app: &AppHandle, status: &str, message: &str) {
    let show = state(app).settings().show_overlay || status == "error";
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.emit("status", json!({ "status": status, "message": message }));
        if status == "idle" {
            let _ = w.hide();
        } else if show {
            position_overlay(app, &w);
            let _ = w.show();
        }
    }
}

fn position_overlay(app: &AppHandle, w: &tauri::WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let (Some(m), Ok(size)) = (monitor, w.outer_size()) {
        let area = m.work_area();
        let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
        let y = area.position.y + area.size.height as i32
            - size.height as i32
            - (60.0 * m.scale_factor()) as i32;
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

fn hide_overlay_later(app: &AppHandle, ms: u64) {
    let app = app.clone();
    let session = state(&app).session.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let st = state(&app);
        // Only hide if nothing new started in the meantime.
        if st.session.load(Ordering::SeqCst) == session
            && st.recording.lock().is_none()
            && st.pending.load(Ordering::SeqCst) == 0
        {
            overlay_status(&app, "idle", "");
        }
    });
}

fn set_tray_recording(app: &AppHandle, recording: bool) {
    if let Some(tray) = app.tray_by_id("main") {
        let bytes = if recording { TRAY_ICON_REC } else { TRAY_ICON };
        if let Ok(img) = Image::from_bytes(bytes) {
            // The idle icon is a template so macOS tints it for light/dark
            // menu bars; the red recording icon keeps its color.
            let _ = if recording { tray.set_icon(Some(img)) } else { tray.set_icon_templated(Some(img)) };
        }
        let _ = tray.set_tooltip(Some(if recording { "VoxKey: recording" } else { "VoxKey" }));
    }
}

fn show_error(app: &AppHandle, msg: &str) {
    eprintln!("VoxKey error: {msg}");
    if state(app).settings().sounds {
        audio::play_tones(audio::ERROR_TONES);
    }
    overlay_status(app, "error", msg);
    let _ = app.emit("app-error", msg);
    hide_overlay_later(app, 6000);
}

// ---------------------------------------------------------------------------
// Recording pipeline (runs on one worker thread so presses are serialized)
// ---------------------------------------------------------------------------

fn escape_shortcut() -> Shortcut {
    Shortcut::new(None, Code::Escape)
}

fn worker(app: AppHandle, rx: mpsc::Receiver<Cmd>) {
    for cmd in rx {
        let recording = state(&app).recording.lock().is_some();
        match cmd {
            Cmd::Toggle if recording => stop_recording(&app),
            Cmd::Toggle | Cmd::Start => {
                if !recording {
                    start_recording(&app)
                }
            }
            Cmd::Stop => stop_recording(&app),
            Cmd::Cancel => cancel_recording(&app),
        }
    }
}

fn start_recording(app: &AppHandle) {
    let st = state(app);
    let s = st.settings();
    let device = st.local.lock().input_device.clone();
    match audio::Recording::start(device.as_deref()) {
        Ok(rec) => {
            let level = rec.level.clone();
            *st.recording.lock() = Some(rec);
            let session = st.session.fetch_add(1, Ordering::SeqCst) + 1;
            if s.sounds {
                audio::play_tones(audio::START_TONES);
            }
            set_tray_recording(app, true);
            overlay_status(app, "recording", "");
            let _ = app.global_shortcut().register(escape_shortcut());
            let _ = app.emit("recording", true);

            // Level meter + max length guard.
            let app2 = app.clone();
            let started = Instant::now();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(70));
                let st = state(&app2);
                if st.session.load(Ordering::SeqCst) != session || st.recording.lock().is_none() {
                    break;
                }
                let lvl = f32::from_bits(level.load(Ordering::Relaxed));
                let elapsed = started.elapsed().as_secs_f32();
                if let Some(w) = app2.get_webview_window("overlay") {
                    let _ = w.emit("level", json!({ "level": lvl, "elapsed": elapsed }));
                }
                if elapsed >= st.settings().max_seconds.max(5) as f32 {
                    st.send(Cmd::Stop);
                    break;
                }
            });
        }
        Err(e) => show_error(app, &e),
    }
}

fn end_recording(app: &AppHandle) -> Option<audio::Captured> {
    let st = state(app);
    let rec = st.recording.lock().take()?;
    let _ = app.global_shortcut().unregister(escape_shortcut());
    set_tray_recording(app, false);
    let _ = app.emit("recording", false);
    Some(rec.finish())
}

fn cancel_recording(app: &AppHandle) {
    if end_recording(app).is_some() {
        overlay_status(app, "cancelled", "Cancelled");
        hide_overlay_later(app, 700);
    }
}

fn stop_recording(app: &AppHandle) {
    let Some(captured) = end_recording(app) else { return };
    let st = state(app);
    let s = st.settings();
    if s.sounds {
        audio::play_tones(audio::STOP_TONES);
    }
    let seconds = captured.seconds();
    if seconds < 0.3 || audio::peak(&captured.samples) < 0.002 {
        overlay_status(app, "cancelled", "Nothing heard");
        hide_overlay_later(app, 1200);
        return;
    }

    st.pending.fetch_add(1, Ordering::SeqCst);
    overlay_status(app, "transcribing", "");
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = async {
            let wav = audio::encode_wav(&captured)?;
            openrouter::transcribe(&s.api_key, &s.model, wav, &s.language, &s.vocabulary).await
        }
        .await;
        let st = state(&app);
        st.pending.fetch_sub(1, Ordering::SeqCst);
        match result {
            Ok(t) => deliver(&app, &s, t, seconds),
            Err(e) => show_error(&app, &e),
        }
    });
}

fn deliver(app: &AppHandle, s: &Settings, t: openrouter::Transcript, seconds: f32) {
    let mut text = t.text.trim().to_string();
    if text.is_empty() {
        overlay_status(app, "cancelled", "No speech detected");
        hide_overlay_later(app, 1500);
        return;
    }
    if s.trailing_space {
        text.push(' ');
    }

    // History
    {
        let st = state(app);
        let mut h = st.history.lock();
        h.insert(
            0,
            HistoryItem {
                id: chrono::Utc::now().timestamp_millis(),
                text: text.clone(),
                created_at: chrono::Local::now().to_rfc3339(),
                seconds,
                model: s.model.clone(),
                cost: t.cost,
            },
        );
        h.truncate(s.history_limit.max(1));
        let _ = settings::save_history(&h);
    }
    let _ = app.emit("history-updated", ());

    let auto_paste = s.auto_paste;
    let restore = s.restore_clipboard;
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        let previous = if restore && auto_paste { paste::get_clipboard() } else { None };
        if let Err(e) = paste::set_clipboard(&text) {
            show_error(&app2, &e);
            return;
        }
        if auto_paste {
            std::thread::sleep(Duration::from_millis(60));
            if let Err(e) = paste::send_paste() {
                show_error(&app2, &e);
                return;
            }
        }
        if let Some(prev) = previous {
            let app3 = app2.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(600));
                let _ = app3.run_on_main_thread(move || {
                    let _ = paste::set_clipboard(&prev);
                });
            });
        }
        let msg = if auto_paste { "Pasted" } else { "Copied" };
        overlay_status(&app2, "done", msg);
        hide_overlay_later(&app2, 900);
    });
}

// ---------------------------------------------------------------------------
// Settings application
// ---------------------------------------------------------------------------

fn apply_hotkey(app: &AppHandle) {
    let st = state(app);
    let hotkey = st.settings().hotkey;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if st.recording.lock().is_some() {
        let _ = gs.register(escape_shortcut());
    }
    let err = if let Some(key) = modkey::ModKey::parse(&hotkey) {
        // A lone modifier (e.g. Right Command) needs the low-level listener.
        let res = modkey::set_target(Some(key)).err();
        if res.is_some() {
            retry_hotkey_later(app);
        }
        res
    } else {
        let _ = modkey::set_target(None);
        match hotkey.parse::<Shortcut>() {
            Ok(sc) => gs
                .register(sc)
                .err()
                .map(|e| format!("Could not register hotkey {hotkey}: {e}. Another app may already use it.")),
            Err(e) => Some(format!("Invalid hotkey {hotkey}: {e}")),
        }
    };
    let changed = *st.hotkey_error.lock() != err;
    if let Some(e) = &err {
        eprintln!("{e}");
        if changed {
            let _ = app.emit("app-error", e.clone());
        }
    }
    *st.hotkey_error.lock() = err;
    if changed {
        let _ = app.emit("settings-changed", ());
    }
}

/// The modifier-key listener can fail until the user grants Accessibility
/// permission on macOS. Keep trying quietly so it starts working as soon as
/// they do, without a restart.
fn retry_hotkey_later(app: &AppHandle) {
    static RETRYING: AtomicBool = AtomicBool::new(false);
    if RETRYING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        RETRYING.store(false, Ordering::SeqCst);
        if state(&app).hotkey_error.lock().is_some() {
            apply_hotkey(&app);
        }
    });
}

/// Turn modifier-key listener events into recording commands.
fn on_modkey(app: &AppHandle, ev: modkey::Event) {
    use modkey::Event;
    let st = state(app);
    let hold = st.settings().mode == "hold";
    match ev {
        Event::Down if hold => st.send(Cmd::Start),
        // The key was used as part of a normal shortcut (e.g. Cmd+C), so
        // this was not meant as dictation.
        Event::Interrupted if hold => st.send(Cmd::Cancel),
        Event::Up { .. } if hold => st.send(Cmd::Stop),
        // Toggle mode acts on a clean tap: press and release on its own.
        Event::Up { clean: true } => {
            let mut last = st.last_toggle.lock();
            if last.map(|t| t.elapsed() < Duration::from_millis(250)).unwrap_or(false) {
                return;
            }
            *last = Some(Instant::now());
            st.send(Cmd::Toggle);
        }
        _ => {}
    }
}

fn validate_hotkey(hotkey: &str) -> Result<(), String> {
    if modkey::ModKey::parse(hotkey).is_some() {
        return Ok(());
    }
    hotkey.parse::<Shortcut>().map(|_| ()).map_err(|e| format!("That hotkey is not valid: {e}"))
}

fn apply_autostart(app: &AppHandle) {
    let want = state(app).settings().launch_at_login;
    let al = app.autolaunch();
    if al.is_enabled().unwrap_or(false) != want {
        let _ = if want { al.enable() } else { al.disable() };
    }
}

fn current_settings_path(app: &AppHandle) -> PathBuf {
    settings::settings_path(&state(app).local.lock())
}

fn persist_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let path = current_settings_path(app);
    settings::save_settings(&path, s)?;
    *state(app).settings_mtime.lock() = settings::mtime(&path);
    Ok(())
}

/// Called when settings changed (saved locally or synced from elsewhere).
fn settings_changed(app: &AppHandle) {
    apply_hotkey(app);
    apply_autostart(app);
    update_dock(app);
    let _ = app.emit("settings-changed", ());
}

/// Poll the settings file so edits from another computer (via the synced
/// folder) apply without restarting.
fn watch_settings(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(3));
        let path = current_settings_path(&app);
        let m = settings::mtime(&path);
        let st = state(&app);
        let changed = { *st.settings_mtime.lock() != m };
        if changed && m.is_some() {
            if let Some(new) = settings::load_settings(&path) {
                *st.settings_mtime.lock() = m;
                let differs = *st.settings.lock() != new;
                if differs {
                    *st.settings.lock() = new;
                    settings_changed(&app);
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Commands for the settings window
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct UiState {
    settings: Settings,
    settings_path: String,
    sync_dir: Option<String>,
    input_device: Option<String>,
    input_devices: Vec<String>,
    hotkey_error: Option<String>,
    recording: bool,
    version: String,
    platform: String,
}

fn ui_state(app: &AppHandle) -> UiState {
    let st = state(app);
    let local = st.local.lock().clone();
    let hotkey_error = st.hotkey_error.lock().clone();
    let recording = st.recording.lock().is_some();
    UiState {
        settings: st.settings(),
        settings_path: settings::settings_path(&local).display().to_string(),
        sync_dir: local.sync_dir.map(|p| p.display().to_string()),
        input_device: local.input_device,
        input_devices: audio::input_device_names(),
        hotkey_error,
        recording,
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
fn get_state(app: AppHandle) -> UiState {
    ui_state(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<UiState, String> {
    validate_hotkey(&settings.hotkey)?;
    persist_settings(&app, &settings)?;
    *state(&app).settings.lock() = settings;
    settings_changed(&app);
    Ok(ui_state(&app))
}

#[derive(Serialize)]
struct FolderResult {
    state: UiState,
    adopted: bool,
}

#[tauri::command]
async fn pick_sync_folder(app: AppHandle) -> Result<Option<FolderResult>, String> {
    let picked = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Choose a synced folder (iCloud Drive, OneDrive, Dropbox, Google Drive...)")
                .blocking_pick_folder()
        })
        .await
        .map_err(|e| e.to_string())?
    };
    let Some(folder) = picked else { return Ok(None) };
    let dir = folder.into_path().map_err(|e| e.to_string())?;
    let dir = dir.join("VoxKey");
    let path = dir.join(settings::SETTINGS_FILE);
    let st = state(&app);

    // If another computer already saved settings there, use them. Otherwise
    // copy this computer's settings into the folder.
    let existing = settings::load_settings(&path);
    let adopted = existing.is_some();
    {
        let mut local = st.local.lock();
        local.sync_dir = Some(dir);
        settings::save_local(&local)?;
    }
    match existing {
        Some(s) => {
            *st.settings.lock() = s;
            *st.settings_mtime.lock() = settings::mtime(&path);
        }
        None => persist_settings(&app, &st.settings())?,
    }
    settings_changed(&app);
    Ok(Some(FolderResult { state: ui_state(&app), adopted }))
}

#[tauri::command]
fn use_local_settings(app: AppHandle) -> Result<UiState, String> {
    let st = state(&app);
    {
        let mut local = st.local.lock();
        local.sync_dir = None;
        settings::save_local(&local)?;
    }
    persist_settings(&app, &st.settings())?;
    Ok(ui_state(&app))
}

#[tauri::command]
fn set_input_device(app: AppHandle, name: Option<String>) -> Result<(), String> {
    let st = state(&app);
    let mut local = st.local.lock();
    local.input_device = name.filter(|n| !n.is_empty());
    settings::save_local(&local)
}

#[tauri::command]
async fn test_key(key: String) -> Result<openrouter::KeyInfo, String> {
    openrouter::key_info(&key).await
}

#[tauri::command]
async fn list_models(key: String) -> Result<Vec<openrouter::ModelInfo>, String> {
    openrouter::stt_models(&key).await
}

#[tauri::command]
fn get_history(app: AppHandle) -> Vec<HistoryItem> {
    state(&app).history.lock().clone()
}

#[tauri::command]
fn delete_history_item(app: AppHandle, id: Option<i64>) -> Result<(), String> {
    let st = state(&app);
    let mut h = st.history.lock();
    match id {
        Some(id) => h.retain(|x| x.id != id),
        None => h.clear(),
    }
    settings::save_history(&h)
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    paste::set_clipboard(&text)
}

#[tauri::command]
fn toggle_recording(app: AppHandle) {
    state(&app).send(Cmd::Toggle);
}

#[tauri::command]
fn pause_hotkey(app: AppHandle, paused: bool) {
    // While the user is recording a new hotkey in the settings window, the
    // current one must not fire.
    if paused {
        let _ = app.global_shortcut().unregister_all();
        let _ = modkey::set_target(None);
    } else {
        apply_hotkey(&app);
    }
}

#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !(url.starts_with("https://") || url.starts_with("x-apple.systempreferences:") || url.starts_with("ms-settings:")) {
        return Err("Unsupported link".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// App setup
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Updates (GitHub Releases, signed with the updater key)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

async fn check_for_update(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Could not check for updates: {e}"))?;
    let info = update.map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone() });
    let st = state(app);
    *st.update.lock() = info.clone();
    if let Some(item) = st.update_item.lock().as_ref() {
        let label = match &info {
            Some(i) => format!("Install update {}...", i.version),
            None => "Check for updates".to_string(),
        };
        let _ = item.set_text(label);
    }
    if let Some(i) = &info {
        let _ = app.emit("update-available", i.clone());
    }
    Ok(info)
}

async fn install_latest(app: &AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Could not check for updates: {e}"))?
        .ok_or_else(|| "VoxKey is already up to date.".to_string())?;
    overlay_status(app, "transcribing", "");
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.emit("status", json!({ "status": "transcribing", "message": "Updating VoxKey..." }));
    }
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Update failed: {e}"))?;
    app.restart();
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    check_for_update(&app).await
}

#[tauri::command]
fn get_update(app: AppHandle) -> Option<UpdateInfo> {
    state(&app).update.lock().clone()
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    install_latest(&app).await
}

fn on_update_menu(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let has_update = state(&app).update.lock().is_some();
        let result = if has_update {
            install_latest(&app).await
        } else {
            match check_for_update(&app).await {
                Ok(Some(_)) => {
                    show_main(&app, Some("settings"));
                    Ok(())
                }
                Ok(None) => {
                    overlay_status(&app, "done", "VoxKey is up to date");
                    hide_overlay_later(&app, 2000);
                    Ok(())
                }
                Err(e) => Err(e),
            }
        };
        if let Err(e) = result {
            show_error(&app, &e);
        }
    });
}

fn schedule_update_checks(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio_sleep(Duration::from_secs(15)).await;
        loop {
            let _ = check_for_update(&app).await;
            tokio_sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

/// macOS: show a Dock icon while the Settings window is open (or always, if
/// the user asked for it) so VoxKey is easy to find even when the menu bar
/// icon is hidden behind the notch.
fn update_dock(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let window_open = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        let policy = if state(app).settings().show_in_dock || window_open {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

fn show_main(app: &AppHandle, tab: Option<&str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        update_dock(app);
        let _ = w.unminimize();
        let _ = w.set_focus();
        if let Some(tab) = tab {
            let _ = w.emit("show-tab", tab);
        }
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Start / stop dictation", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings...", true, None::<&str>)?;
    let history = MenuItem::with_id(app, "history", "History...", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit VoxKey", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&toggle, &sep, &settings, &history, &update, &sep2, &quit])?;
    *state(app).update_item.lock() = Some(update);

    TrayIconBuilder::with_id("main")
        .icon_templated(Image::from_bytes(TRAY_ICON)?)
        .tooltip("VoxKey")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => state(app).send(Cmd::Toggle),
            "settings" => show_main(app, Some("settings")),
            "history" => show_main(app, Some("history")),
            "update" => on_update_menu(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn build_overlay(app: &AppHandle) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
        .title("VoxKey")
        .inner_size(220.0, 46.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false);
    builder.build()?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let local = settings::load_local();
    let path = settings::settings_path(&local);
    let loaded = settings::load_settings(&path);
    let first_run = loaded.is_none();
    let initial = loaded.unwrap_or_default();
    let (tx, rx) = mpsc::channel::<Cmd>();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app, Some("settings"));
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let st = state(app);
                    if shortcut.matches(Modifiers::empty(), Code::Escape) {
                        if event.state() == ShortcutState::Pressed {
                            st.send(Cmd::Cancel);
                        }
                        return;
                    }
                    let hold = st.settings().mode == "hold";
                    match event.state() {
                        ShortcutState::Pressed if hold => st.send(Cmd::Start),
                        ShortcutState::Released if hold => st.send(Cmd::Stop),
                        ShortcutState::Pressed => {
                            // Ignore key auto-repeat / double fires.
                            let mut last = st.last_toggle.lock();
                            if last.map(|t| t.elapsed() < Duration::from_millis(250)).unwrap_or(false) {
                                return;
                            }
                            *last = Some(Instant::now());
                            st.send(Cmd::Toggle);
                        }
                        _ => {}
                    }
                })
                .build(),
        )
        .manage(AppState {
            settings: Mutex::new(initial.clone()),
            local: Mutex::new(local),
            settings_mtime: Mutex::new(settings::mtime(&path)),
            recording: Mutex::new(None),
            session: AtomicU64::new(0),
            pending: AtomicUsize::new(0),
            history: Mutex::new(settings::load_history()),
            hotkey_error: Mutex::new(None),
            cmd_tx: Mutex::new(tx),
            last_toggle: Mutex::new(None),
            update: Mutex::new(None),
            update_item: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_settings,
            pick_sync_folder,
            use_local_settings,
            set_input_device,
            test_key,
            list_models,
            get_history,
            delete_history_item,
            copy_text,
            toggle_recording,
            pause_hotkey,
            open_external,
            check_update,
            get_update,
            install_update,
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(if initial.show_in_dock {
                tauri::ActivationPolicy::Regular
            } else {
                tauri::ActivationPolicy::Accessory
            });

            let handle = app.handle().clone();
            if first_run {
                let _ = persist_settings(&handle, &initial);
            }
            let mk = handle.clone();
            modkey::set_callback(move |ev| on_modkey(&mk, ev));
            build_tray(&handle)?;
            build_overlay(&handle)?;
            apply_hotkey(&handle);
            apply_autostart(&handle);
            watch_settings(handle.clone());
            schedule_update_checks(handle.clone());
            let worker_handle = handle.clone();
            std::thread::spawn(move || worker(worker_handle, rx));

            if initial.api_key.trim().is_empty() {
                show_main(&handle, Some("settings"));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                    update_dock(window.app_handle());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building VoxKey")
        .run(|app, event| match event {
            // Keep running in the tray when the settings window closes.
            tauri::RunEvent::ExitRequested { api, code, .. } if code.is_none() => {
                api.prevent_exit();
            }
            // Clicking the Dock icon (or opening the app again) shows Settings.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => show_main(app, Some("settings")),
            _ => {
                let _ = app;
            }
        });
}
