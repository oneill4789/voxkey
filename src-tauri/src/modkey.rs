//! Single modifier-key hotkeys, such as "hold Right Command to talk".
//!
//! The global-shortcut plugin needs a modifier plus a normal key, so a lone
//! modifier is handled here with a low-level keyboard listener: a Quartz event
//! tap on macOS and a WH_KEYBOARD_LL hook on Windows. Both tell left and right
//! modifiers apart.
//!
//! The listener reports three things about the chosen key:
//! - `Down`: it was pressed.
//! - `Interrupted`: while it was held, another key (or a click) happened, so
//!   the user is typing a normal shortcut like Cmd+C and not dictating.
//! - `Up { clean }`: it was released; `clean` is false after an interruption.

use parking_lot::Mutex;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModKey {
    LeftCmd,
    RightCmd,
    LeftShift,
    RightShift,
    LeftAlt,
    RightAlt,
    LeftCtrl,
    RightCtrl,
    Fn,
}

impl ModKey {
    /// Parse the hotkey strings the settings window writes. These match the
    /// browser's KeyboardEvent.code names.
    pub fn parse(s: &str) -> Option<ModKey> {
        Some(match s.trim() {
            "MetaLeft" | "OSLeft" => ModKey::LeftCmd,
            "MetaRight" | "OSRight" => ModKey::RightCmd,
            "ShiftLeft" => ModKey::LeftShift,
            "ShiftRight" => ModKey::RightShift,
            "AltLeft" => ModKey::LeftAlt,
            "AltRight" => ModKey::RightAlt,
            "ControlLeft" => ModKey::LeftCtrl,
            "ControlRight" => ModKey::RightCtrl,
            "Fn" => ModKey::Fn,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Down,
    Interrupted,
    Up { clean: bool },
}

type Callback = Box<dyn Fn(Event) + Send + Sync>;

static CALLBACK: OnceLock<Callback> = OnceLock::new();
static TRACKER: Mutex<Tracker> = Mutex::new(Tracker { target: None, held: false, dirty: false });
static STARTED: Mutex<bool> = Mutex::new(false);

struct Tracker {
    target: Option<ModKey>,
    held: bool,
    dirty: bool,
}

/// What the platform listener saw.
#[derive(Clone, Copy, Debug)]
enum Raw {
    /// The target key changed state.
    Target { pressed: bool },
    /// Any other key went down, a different modifier changed, or a click.
    Other,
}

fn feed(raw: Raw) {
    let ev = {
        let mut t = TRACKER.lock();
        if t.target.is_none() {
            return;
        }
        match raw {
            Raw::Target { pressed: true } if !t.held => {
                t.held = true;
                t.dirty = false;
                Some(Event::Down)
            }
            Raw::Target { pressed: false } if t.held => {
                t.held = false;
                Some(Event::Up { clean: !t.dirty })
            }
            Raw::Other if t.held && !t.dirty => {
                t.dirty = true;
                Some(Event::Interrupted)
            }
            _ => None,
        }
    };
    if let (Some(ev), Some(cb)) = (ev, CALLBACK.get()) {
        cb(ev);
    }
}

/// Set the function that receives events. Call once at startup.
pub fn set_callback(cb: impl Fn(Event) + Send + Sync + 'static) {
    let _ = CALLBACK.set(Box::new(cb));
}

/// Listen for `key`, or stop listening with `None`. Starts the platform
/// listener the first time it is needed.
pub fn set_target(key: Option<ModKey>) -> Result<(), String> {
    {
        let mut t = TRACKER.lock();
        if t.target != key {
            t.held = false;
            t.dirty = false;
        }
        t.target = key;
    }
    if let Some(k) = key {
        check_supported(k)?;
        let mut started = STARTED.lock();
        if !*started {
            platform::start()?;
            *started = true;
        }
    }
    Ok(())
}

fn check_supported(key: ModKey) -> Result<(), String> {
    if cfg!(target_os = "macos") || (cfg!(target_os = "windows") && key != ModKey::Fn) {
        Ok(())
    } else if key == ModKey::Fn {
        Err("The Fn key can only be used as a hotkey on a Mac.".into())
    } else {
        Err("A single modifier key as the hotkey is only supported on macOS and Windows.".into())
    }
}

fn current_target() -> Option<ModKey> {
    TRACKER.lock().target
}

// ---------------------------------------------------------------------------
// macOS: Quartz event tap
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod platform {
    use super::{current_target, feed, ModKey, Raw};
    use std::ffi::c_void;
    use std::sync::mpsc;

    type CGEventRef = *mut c_void;
    type CFMachPortRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFStringRef = *const c_void;
    type TapCallback = extern "C" fn(*mut c_void, u32, CGEventRef, *mut c_void) -> CGEventRef;

    const KCG_SESSION_EVENT_TAP: u32 = 1;
    const KCG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const KCG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;

    const LEFT_MOUSE_DOWN: u32 = 1;
    const RIGHT_MOUSE_DOWN: u32 = 3;
    const KEY_DOWN: u32 = 10;
    const FLAGS_CHANGED: u32 = 12;
    const OTHER_MOUSE_DOWN: u32 = 25;
    const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

    const FIELD_KEYCODE: u32 = 9;
    const FIELD_SOURCE_PID: u32 = 41;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: TapCallback,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventGetFlags(event: CGEventRef) -> u64;
        fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopCommonModes: CFStringRef;
        fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: CFMachPortRef, order: isize) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
        fn CFRunLoopRun();
    }

    /// Virtual keycode and device-dependent flag bit (from IOKit's
    /// NX_DEVICE*KEYMASK) for each key, so left and right are told apart.
    fn key_info(k: ModKey) -> (i64, u64) {
        match k {
            ModKey::LeftCtrl => (59, 0x0000_0001),
            ModKey::LeftShift => (56, 0x0000_0002),
            ModKey::RightShift => (60, 0x0000_0004),
            ModKey::LeftCmd => (55, 0x0000_0008),
            ModKey::RightCmd => (54, 0x0000_0010),
            ModKey::LeftAlt => (58, 0x0000_0020),
            ModKey::RightAlt => (61, 0x0000_0040),
            ModKey::RightCtrl => (62, 0x0000_2000),
            ModKey::Fn => (63, 0x0080_0000), // kCGEventFlagMaskSecondaryFn
        }
    }

    static mut TAP: CFMachPortRef = std::ptr::null_mut();

    extern "C" fn callback(_proxy: *mut c_void, kind: u32, event: CGEventRef, _info: *mut c_void) -> CGEventRef {
        unsafe {
            if kind == TAP_DISABLED_BY_TIMEOUT || kind == TAP_DISABLED_BY_USER_INPUT {
                // macOS switches a tap off if it is ever slow; turn it back on.
                if !TAP.is_null() {
                    CGEventTapEnable(TAP, true);
                }
                return event;
            }
            // Ignore our own simulated Cmd+V / Ctrl+V so a paste never
            // looks like a hotkey tap.
            if CGEventGetIntegerValueField(event, FIELD_SOURCE_PID) == std::process::id() as i64 {
                return event;
            }
            let Some(target) = current_target() else { return event };
            match kind {
                FLAGS_CHANGED => {
                    let (code, mask) = key_info(target);
                    if CGEventGetIntegerValueField(event, FIELD_KEYCODE) == code {
                        feed(Raw::Target { pressed: CGEventGetFlags(event) & mask != 0 });
                    } else {
                        feed(Raw::Other);
                    }
                }
                KEY_DOWN | LEFT_MOUSE_DOWN | RIGHT_MOUSE_DOWN | OTHER_MOUSE_DOWN => feed(Raw::Other),
                _ => {}
            }
        }
        // Listen only: always pass the event on unchanged.
        event
    }

    pub fn start() -> Result<(), String> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("voxkey-modkey".into())
            .spawn(move || unsafe {
                // Check first: creating the tap without permission can make
                // macOS show its dialog, and we retry every few seconds.
                if !crate::permissions::check_and_prompt_once() {
                    let _ = tx.send(Err(crate::permissions::missing_message(
                        "use a single modifier key as the hotkey",
                    )));
                    return;
                }
                let mask = (1u64 << KEY_DOWN)
                    | (1u64 << FLAGS_CHANGED)
                    | (1u64 << LEFT_MOUSE_DOWN)
                    | (1u64 << RIGHT_MOUSE_DOWN)
                    | (1u64 << OTHER_MOUSE_DOWN);
                let tap = CGEventTapCreate(
                    KCG_SESSION_EVENT_TAP,
                    KCG_HEAD_INSERT_EVENT_TAP,
                    KCG_EVENT_TAP_OPTION_DEFAULT,
                    mask,
                    callback,
                    std::ptr::null_mut(),
                );
                if tap.is_null() {
                    let _ = tx.send(Err(crate::permissions::missing_message(
                        "use a single modifier key as the hotkey",
                    )));
                    return;
                }
                TAP = tap;
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
                CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
                CGEventTapEnable(tap, true);
                let _ = tx.send(Ok(()));
                CFRunLoopRun();
            })
            .map_err(|e| format!("Could not start the key listener: {e}"))?;
        rx.recv().unwrap_or_else(|_| Err("The key listener stopped unexpectedly.".into()))
    }
}

// ---------------------------------------------------------------------------
// Windows: low-level keyboard + mouse hooks
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod platform {
    use super::{current_target, feed, ModKey, Raw};
    use std::sync::mpsc;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, SetWindowsHookExW, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
        WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
        WM_SYSKEYUP, WM_XBUTTONDOWN,
    };

    fn vk(k: ModKey) -> u32 {
        match k {
            ModKey::LeftCmd => 0x5B,  // VK_LWIN
            ModKey::RightCmd => 0x5C, // VK_RWIN
            ModKey::LeftShift => 0xA0,
            ModKey::RightShift => 0xA1,
            ModKey::LeftCtrl => 0xA2,
            ModKey::RightCtrl => 0xA3,
            ModKey::LeftAlt => 0xA4,
            ModKey::RightAlt => 0xA5,
            ModKey::Fn => 0,
        }
    }

    unsafe extern "system" fn kb_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let info = &*(lparam as *const KBDLLHOOKSTRUCT);
            // Skip simulated input, including our own Ctrl+V.
            if info.flags & LLKHF_INJECTED == 0 {
                if let Some(target) = current_target() {
                    let msg = wparam as u32;
                    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                    let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                    if info.vkCode == vk(target) {
                        // Held keys auto-repeat; the tracker ignores repeats.
                        if down || up {
                            feed(Raw::Target { pressed: down });
                        }
                    } else if down {
                        feed(Raw::Other);
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let msg = wparam as u32;
            if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
                feed(Raw::Other);
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub fn start() -> Result<(), String> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("voxkey-modkey".into())
            .spawn(move || unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), module, 0);
                if kb.is_null() {
                    let _ = tx.send(Err("Could not install the keyboard listener for the hotkey.".into()));
                    return;
                }
                let _ = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
                let _ = tx.send(Ok(()));
                // Low-level hooks are called through this thread's message loop.
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
            })
            .map_err(|e| format!("Could not start the key listener: {e}"))?;
        rx.recv().unwrap_or_else(|_| Err("The key listener stopped unexpectedly.".into()))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    pub fn start() -> Result<(), String> {
        Err("A single modifier key as the hotkey is only supported on macOS and Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codes() {
        assert_eq!(ModKey::parse("MetaRight"), Some(ModKey::RightCmd));
        assert_eq!(ModKey::parse("AltLeft"), Some(ModKey::LeftAlt));
        assert_eq!(ModKey::parse("Fn"), Some(ModKey::Fn));
        assert_eq!(ModKey::parse("CmdOrCtrl+Shift+Space"), None);
        assert_eq!(ModKey::parse("F6"), None);
    }

    #[test]
    fn tap_hold_and_interrupt() {
        // Drive the tracker directly; no platform listener needed.
        TRACKER.lock().target = Some(ModKey::RightCmd);
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        set_callback(move |e| s2.lock().push(e));

        feed(Raw::Target { pressed: true });
        feed(Raw::Target { pressed: true }); // auto-repeat is ignored
        feed(Raw::Target { pressed: false });
        feed(Raw::Other); // not held: ignored
        feed(Raw::Target { pressed: true });
        feed(Raw::Other);
        feed(Raw::Other);
        feed(Raw::Target { pressed: false });

        assert_eq!(
            *seen.lock(),
            vec![Event::Down, Event::Up { clean: true }, Event::Down, Event::Interrupted, Event::Up { clean: false }]
        );
        TRACKER.lock().target = None;
    }
}
