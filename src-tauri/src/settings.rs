//! Settings storage.
//!
//! Two files are involved:
//! * `local.json` in the per-machine config dir. It is never synced and holds
//!   machine-specific things (which microphone to use) plus the folder where the
//!   shared settings live.
//! * `voxkey-settings.json` in the "sync folder". By default that is the same
//!   per-machine config dir, but the user can point it at iCloud Drive,
//!   OneDrive, Dropbox, Google Drive, etc. Every computer pointed at the same
//!   folder then shares the API key, model, hotkey and vocabulary.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "voxkey-settings.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// OpenRouter API key (sk-or-...).
    pub api_key: String,
    /// OpenRouter model slug used for speech-to-text.
    pub model: String,
    /// ISO-639-1 language code. Empty means auto-detect.
    pub language: String,
    /// Free text sent as the transcription prompt. Good for names, jargon,
    /// and spelling preferences.
    pub vocabulary: String,
    /// Global shortcut, e.g. "CmdOrCtrl+Shift+Space".
    pub hotkey: String,
    /// "toggle" (press to start, press to stop) or "hold" (hold to talk).
    pub mode: String,
    /// Paste the transcript at the cursor after copying it.
    pub auto_paste: bool,
    /// Put the previous clipboard contents back after pasting.
    pub restore_clipboard: bool,
    /// Append a space after the transcript, handy for dictating in pieces.
    pub trailing_space: bool,
    /// Play start/stop sounds.
    pub sounds: bool,
    /// Show the floating recording indicator.
    pub show_overlay: bool,
    /// Start VoxKey when you log in.
    pub launch_at_login: bool,
    /// macOS: keep a Dock icon even when the Settings window is closed.
    pub show_in_dock: bool,
    /// Recording is stopped automatically after this many seconds.
    pub max_seconds: u32,
    /// Number of transcripts kept in history (per computer).
    pub history_limit: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: "openai/gpt-4o-mini-transcribe".into(),
            language: String::new(),
            vocabulary: String::new(),
            hotkey: "CmdOrCtrl+Shift+Space".into(),
            mode: "toggle".into(),
            auto_paste: true,
            restore_clipboard: false,
            trailing_space: false,
            sounds: true,
            show_overlay: true,
            launch_at_login: false,
            show_in_dock: false,
            max_seconds: 600,
            history_limit: 100,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LocalConfig {
    /// Folder holding `voxkey-settings.json`. None means the local config dir.
    pub sync_dir: Option<PathBuf>,
    /// Name of the microphone to use. None means the system default.
    pub input_device: Option<String>,
}

pub fn local_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("VoxKey")
}

pub fn data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("VoxKey")
}

fn local_config_path() -> PathBuf {
    local_dir().join("local.json")
}

pub fn load_local() -> LocalConfig {
    fs::read_to_string(local_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_local(cfg: &LocalConfig) -> Result<(), String> {
    write_json(&local_config_path(), cfg)
}

pub fn settings_path(local: &LocalConfig) -> PathBuf {
    local
        .sync_dir
        .clone()
        .unwrap_or_else(local_dir)
        .join(SETTINGS_FILE)
}

pub fn load_settings(path: &Path) -> Option<Settings> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    write_json(path, settings)
}

pub fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Write via a temp file + rename so a half-written file never gets synced.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("Could not save {}: {e}", path.display()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: i64,
    pub text: String,
    pub created_at: String,
    pub seconds: f32,
    pub model: String,
    pub cost: Option<f64>,
}

fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

pub fn load_history() -> Vec<HistoryItem> {
    fs::read_to_string(history_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_history(items: &[HistoryItem]) -> Result<(), String> {
    write_json(&history_path(), &items)
}
