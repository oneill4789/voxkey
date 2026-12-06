//! Clipboard + simulated paste.

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::Duration;

pub fn set_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    cb.set_text(text.to_string()).map_err(|e| format!("Could not copy: {e}"))
}

pub fn get_clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// Send Cmd+V (macOS) or Ctrl+V (Windows/Linux) to the focused app.
/// On macOS this must run on the main thread.
pub fn send_paste() -> Result<(), String> {
    // Check ourselves so the macOS permission dialog shows at most once per
    // launch, not on every dictation. Enigo would prompt on every call.
    if !crate::permissions::check_and_prompt_once() {
        return Err(crate::permissions::missing_message("paste"));
    }
    let settings = Settings { open_prompt_to_get_permissions: false, ..Settings::default() };
    let mut enigo = Enigo::new(&settings).map_err(|e| {
        if cfg!(target_os = "macos") {
            crate::permissions::missing_message("paste") + &format!(" ({e})")
        } else {
            format!("Could not simulate paste: {e}")
        }
    })?;

    #[cfg(target_os = "macos")]
    let (modifier, v) = (Key::Meta, Key::Other(9)); // kVK_ANSI_V, avoids a layout lookup
    #[cfg(not(target_os = "macos"))]
    let (modifier, v) = (Key::Control, Key::Unicode('v'));

    let res = (|| {
        enigo.key(modifier, Direction::Press)?;
        std::thread::sleep(Duration::from_millis(20));
        enigo.key(v, Direction::Click)?;
        std::thread::sleep(Duration::from_millis(20));
        enigo.key(modifier, Direction::Release)
    })();
    res.map_err(|e| format!("Could not simulate paste: {e}"))
}
