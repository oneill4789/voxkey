//! macOS Accessibility ("Device Control and Data Access" on macOS 27) checks.
//!
//! VoxKey needs this permission to press Cmd+V for you and to listen for a
//! single modifier hotkey. Two things matter here:
//!
//! - Asking macOS with the prompt option shows the system "would like to
//!   control this Mac" dialog every time the process is not trusted. Doing
//!   that on every paste or every retry nags the user over and over, so we
//!   show it at most once per launch and otherwise check quietly.
//! - When the switch in System Settings is on but macOS still says no, the
//!   entry belongs to a different copy or signature of the app. The error
//!   names the copy that is actually running so the user can fix the right
//!   one.

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};

    type CFTypeRef = *const c_void;
    type CFDictionaryRef = *const c_void;

    #[repr(C)]
    struct Opaque([u8; 0]);

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
        static kAXTrustedCheckOptionPrompt: CFTypeRef;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: Opaque;
        static kCFTypeDictionaryValueCallBacks: Opaque;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            count: isize,
            key_callbacks: *const Opaque,
            value_callbacks: *const Opaque,
        ) -> CFDictionaryRef;
        fn CFRelease(cf: CFTypeRef);
    }

    static PROMPTED: AtomicBool = AtomicBool::new(false);

    /// Whether macOS trusts this exact copy of the app. Never shows a dialog.
    fn is_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    /// Check, and the first time this launch that the answer is no, let
    /// macOS show its dialog pointing the user at System Settings.
    pub fn check_and_prompt_once() -> bool {
        if is_trusted() {
            return true;
        }
        if PROMPTED.swap(true, Ordering::SeqCst) {
            return false;
        }
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt];
            let values = [kCFBooleanTrue];
            let dict = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let ok = AXIsProcessTrustedWithOptions(dict);
            if !dict.is_null() {
                CFRelease(dict);
            }
            ok
        }
    }
}

/// The running VoxKey.app bundle, e.g. "/Applications/VoxKey.app".
pub fn app_bundle_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let mut p = exe.as_path();
    while let Some(parent) = p.parent() {
        if p.extension().map(|e| e == "app").unwrap_or(false) {
            return Some(p.display().to_string());
        }
        p = parent;
    }
    Some(exe.display().to_string())
}

/// Whether the app may control the keyboard. The first failure each launch
/// shows the macOS permission dialog; later ones stay quiet. Always true off
/// macOS.
pub fn check_and_prompt_once() -> bool {
    #[cfg(target_os = "macos")]
    return mac::check_and_prompt_once();
    #[cfg(not(target_os = "macos"))]
    return true;
}

/// Explain what to do, naming the copy of the app that macOS is judging.
/// `what` finishes "VoxKey needs this permission to ...".
pub fn missing_message(what: &str) -> String {
    let path = app_bundle_path().unwrap_or_else(|| "VoxKey.app".into());
    if path.contains("/AppTranslocation/") {
        return format!(
            "VoxKey needs Accessibility permission to {what}, but macOS is running it from a temporary read-only copy, so the permission can't stick. Quit VoxKey, move VoxKey.app into Applications (or run: xattr -dr com.apple.quarantine /Applications/VoxKey.app), then open it from there."
        );
    }
    format!(
        "VoxKey needs Accessibility permission to {what}. In System Settings > Privacy & Security > Accessibility (called Device Control and Data Access on newer macOS), turn on VoxKey. If it is already on, macOS is holding the permission for a different copy or older build: select VoxKey, remove it with \"-\", then add this copy with \"+\": {path}"
    )
}
