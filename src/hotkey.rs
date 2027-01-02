#[cfg(target_os = "linux")]
mod linux_hotkey {
use crate::types::{HotkeyEvent, ShortcutConfig};
use anyhow::Result;
use crossbeam_channel::Sender;
use evdev::{Device, EventSummary, KeyCode};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::os::unix::fs::DirEntryExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

/// Name used by our own virtual uinput keyboard so we never listen to our own injected keys.
pub(crate) const VIRTUAL_KEYBOARD_NAME: &str = "Vocalize Virtual Keyboard";

/// Canonical key names offered in the Settings UI dropdown.
const SUPPORTED_KEYS: &[&str] = &[
    "Space",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "Tab",
    "Enter",
    "Backspace",
    "Insert",
    "Pause",
    "Escape",
];

/// Returns the list of supported shortcut key names for the Settings UI dropdown.
pub fn supported_key_names() -> &'static [&'static str] {
    SUPPORTED_KEYS
}

/// Parses a human-readable key name (case-insensitive) into an `evdev::KeyCode`.
pub fn parse_key_name(name: &str) -> Option<KeyCode> {
    let normalized = name.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "space" | " " => Some(KeyCode::KEY_SPACE),
        "a" => Some(KeyCode::KEY_A),
        "b" => Some(KeyCode::KEY_B),
        "c" => Some(KeyCode::KEY_C),
        "d" => Some(KeyCode::KEY_D),
        "e" => Some(KeyCode::KEY_E),
        "f" => Some(KeyCode::KEY_F),
        "g" => Some(KeyCode::KEY_G),
        "h" => Some(KeyCode::KEY_H),
        "i" => Some(KeyCode::KEY_I),
        "j" => Some(KeyCode::KEY_J),
        "k" => Some(KeyCode::KEY_K),
        "l" => Some(KeyCode::KEY_L),
        "m" => Some(KeyCode::KEY_M),
        "n" => Some(KeyCode::KEY_N),
        "o" => Some(KeyCode::KEY_O),
        "p" => Some(KeyCode::KEY_P),
        "q" => Some(KeyCode::KEY_Q),
        "r" => Some(KeyCode::KEY_R),
        "s" => Some(KeyCode::KEY_S),
        "t" => Some(KeyCode::KEY_T),
        "u" => Some(KeyCode::KEY_U),
        "v" => Some(KeyCode::KEY_V),
        "w" => Some(KeyCode::KEY_W),
        "x" => Some(KeyCode::KEY_X),
        "y" => Some(KeyCode::KEY_Y),
        "z" => Some(KeyCode::KEY_Z),
        "0" => Some(KeyCode::KEY_0),
        "1" => Some(KeyCode::KEY_1),
        "2" => Some(KeyCode::KEY_2),
        "3" => Some(KeyCode::KEY_3),
        "4" => Some(KeyCode::KEY_4),
        "5" => Some(KeyCode::KEY_5),
        "6" => Some(KeyCode::KEY_6),
        "7" => Some(KeyCode::KEY_7),
        "8" => Some(KeyCode::KEY_8),
        "9" => Some(KeyCode::KEY_9),
        "f1" => Some(KeyCode::KEY_F1),
        "f2" => Some(KeyCode::KEY_F2),
        "f3" => Some(KeyCode::KEY_F3),
        "f4" => Some(KeyCode::KEY_F4),
        "f5" => Some(KeyCode::KEY_F5),
        "f6" => Some(KeyCode::KEY_F6),
        "f7" => Some(KeyCode::KEY_F7),
        "f8" => Some(KeyCode::KEY_F8),
        "f9" => Some(KeyCode::KEY_F9),
        "f10" => Some(KeyCode::KEY_F10),
        "f11" => Some(KeyCode::KEY_F11),
        "f12" => Some(KeyCode::KEY_F12),
        "tab" => Some(KeyCode::KEY_TAB),
        "enter" | "return" => Some(KeyCode::KEY_ENTER),
        "backspace" => Some(KeyCode::KEY_BACKSPACE),
        "insert" | "ins" => Some(KeyCode::KEY_INSERT),
        "delete" | "del" => Some(KeyCode::KEY_DELETE),
        "pause" => Some(KeyCode::KEY_PAUSE),
        "escape" | "esc" => Some(KeyCode::KEY_ESC),
        "home" => Some(KeyCode::KEY_HOME),
        "end" => Some(KeyCode::KEY_END),
        "pageup" | "pgup" => Some(KeyCode::KEY_PAGEUP),
        "pagedown" | "pgdn" => Some(KeyCode::KEY_PAGEDOWN),
        "up" | "arrowup" => Some(KeyCode::KEY_UP),
        "down" | "arrowdown" => Some(KeyCode::KEY_DOWN),
        "left" | "arrowleft" => Some(KeyCode::KEY_LEFT),
        "right" | "arrowright" => Some(KeyCode::KEY_RIGHT),
        "capslock" | "caps" => Some(KeyCode::KEY_CAPSLOCK),
        "scrolllock" => Some(KeyCode::KEY_SCROLLLOCK),
        "grave" | "backtick" | "`" => Some(KeyCode::KEY_GRAVE),
        "minus" | "-" => Some(KeyCode::KEY_MINUS),
        "equal" | "equals" | "=" => Some(KeyCode::KEY_EQUAL),
        "leftbrace" | "openbracket" | "[" => Some(KeyCode::KEY_LEFTBRACE),
        "rightbrace" | "closebracket" | "]" => Some(KeyCode::KEY_RIGHTBRACE),
        "backslash" | "\\" => Some(KeyCode::KEY_BACKSLASH),
        "semicolon" | ";" => Some(KeyCode::KEY_SEMICOLON),
        "apostrophe" | "quote" | "'" => Some(KeyCode::KEY_APOSTROPHE),
        "comma" | "," => Some(KeyCode::KEY_COMMA),
        "dot" | "period" | "." => Some(KeyCode::KEY_DOT),
        "slash" | "/" => Some(KeyCode::KEY_SLASH),
        _ => None,
    }
}

/// Returns true if an evdev device looks like a physical keyboard (and not our own virtual device).
pub(crate) fn is_keyboard_device(dev: &Device) -> bool {
    // `contains`: a grabbing tool re-exposes our keyboard under a prefixed name.
    if dev.name().is_some_and(|n| n.contains(VIRTUAL_KEYBOARD_NAME)) {
        return false;
    }
    let Some(keys) = dev.supported_keys() else {
        return false;
    };
    // Require standard alphanumeric / space / enter keys to avoid mice, power buttons, etc.
    keys.contains(KeyCode::KEY_A)
        && keys.contains(KeyCode::KEY_Z)
        && keys.contains(KeyCode::KEY_SPACE)
}

/// Opens the keyboards that appeared under `/dev/input` since the last call.
///
/// Keyboards come and go while we run: Bluetooth reconnects, and tools that grab the physical
/// keyboard (Handy, keyd) re-send every key through a virtual one created after we started.
/// `seen` holds (path, inode) so a node that is reused by a new device is opened again.
fn add_new_keyboards(seen: &mut HashSet<(PathBuf, u64)>, keyboards: &mut Vec<Device>) {
    let Ok(dir) = std::fs::read_dir("/dev/input") else {
        return;
    };
    let mut present = HashSet::new();
    for entry in dir.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("event") {
            continue;
        }
        let node = (entry.path(), entry.ino());
        present.insert(node.clone());
        if seen.contains(&node) {
            continue;
        }
        // A fresh node is unreadable until udev sets its group; leave it unseen and retry.
        let Ok(dev) = Device::open(&node.0) else {
            present.remove(&node);
            continue;
        };
        if !is_keyboard_device(&dev) {
            continue;
        }
        if let Err(err) = dev.set_nonblocking(true) {
            warn!(path = %node.0.display(), error = %err, "failed to set keyboard non-blocking");
            continue;
        }
        info!(
            path = %node.0.display(),
            name = dev.name().unwrap_or("<unnamed>"),
            "listening for the shortcut on keyboard"
        );
        keyboards.push(dev);
    }
    *seen = present;
}

/// Checks whether any keyboard device under `/dev/input/event*` is readable by the current user.
///
/// Returns `(accessible, detail_message)` with actionable setup guidance when inaccessible.
pub fn check_evdev_access() -> (bool, String) {
    let count = evdev::enumerate()
        .filter(|(_, dev)| is_keyboard_device(dev))
        .count();

    if count > 0 {
        (
            true,
            format!("{count} keyboard device(s) accessible under /dev/input"),
        )
    } else {
        (
            false,
            "No readable keyboard devices in /dev/input/event*. \
             Grant access with: sudo usermod -aG input $USER (then log out and back in)."
                .to_string(),
        )
    }
}

/// Pure state machine tracking modifier keys and shortcut activation transitions.
#[derive(Debug, Default)]
pub(crate) struct HotkeyStateMachine {
    left_ctrl: bool,
    right_ctrl: bool,
    left_alt: bool,
    right_alt: bool,
    left_shift: bool,
    right_shift: bool,
    left_meta: bool,
    right_meta: bool,
    combo_active: bool,
    active_trigger: Option<KeyCode>,
}

impl HotkeyStateMachine {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn ctrl(&self) -> bool {
        self.left_ctrl || self.right_ctrl
    }

    #[inline]
    fn alt(&self) -> bool {
        self.left_alt || self.right_alt
    }

    #[inline]
    fn shift(&self) -> bool {
        self.left_shift || self.right_shift
    }

    #[inline]
    fn super_key(&self) -> bool {
        self.left_meta || self.right_meta
    }

    /// Returns true if any OS-shortcut modifier (Ctrl, Alt, or Super) is held.
    #[inline]
    pub(crate) fn any_os_modifier_held(&self) -> bool {
        self.ctrl() || self.alt() || self.super_key()
    }

    fn update_modifier(&mut self, key: KeyCode, pressed: bool) -> bool {
        match key {
            KeyCode::KEY_LEFTCTRL => self.left_ctrl = pressed,
            KeyCode::KEY_RIGHTCTRL => self.right_ctrl = pressed,
            KeyCode::KEY_LEFTALT => self.left_alt = pressed,
            KeyCode::KEY_RIGHTALT => self.right_alt = pressed,
            KeyCode::KEY_LEFTSHIFT => self.left_shift = pressed,
            KeyCode::KEY_RIGHTSHIFT => self.right_shift = pressed,
            KeyCode::KEY_LEFTMETA => self.left_meta = pressed,
            KeyCode::KEY_RIGHTMETA => self.right_meta = pressed,
            _ => return false,
        }
        true
    }

    /// Every key this state believes is down.
    fn tracked_keys(&self) -> impl Iterator<Item = KeyCode> + use<> {
        [
            (self.left_ctrl, KeyCode::KEY_LEFTCTRL),
            (self.right_ctrl, KeyCode::KEY_RIGHTCTRL),
            (self.left_alt, KeyCode::KEY_LEFTALT),
            (self.right_alt, KeyCode::KEY_RIGHTALT),
            (self.left_shift, KeyCode::KEY_LEFTSHIFT),
            (self.right_shift, KeyCode::KEY_RIGHTSHIFT),
            (self.left_meta, KeyCode::KEY_LEFTMETA),
            (self.right_meta, KeyCode::KEY_RIGHTMETA),
        ]
        .into_iter()
        .filter_map(|(down, key)| down.then_some(key))
        .chain(self.active_trigger)
    }

    /// Releases keys that are no longer down on any keyboard. A keyboard that disconnects with a
    /// key pressed never reports the release, which would block the shortcut and all typing.
    fn release_lost_keys(
        &mut self,
        is_down: impl Fn(KeyCode) -> bool,
        config: &ShortcutConfig,
        enabled: bool,
    ) -> Option<HotkeyEvent> {
        let mut released = None;
        for key in self.tracked_keys().filter(|&key| !is_down(key)) {
            released = released.or(self.handle_key_event(key, 0, config, enabled));
        }
        released
    }

    fn required_modifiers_held(&self, config: &ShortcutConfig) -> bool {
        (!config.ctrl || self.ctrl())
            && (!config.alt || self.alt())
            && (!config.shift || self.shift())
            && (!config.super_key || self.super_key())
    }

    fn exact_modifiers_match(&self, config: &ShortcutConfig) -> bool {
        self.ctrl() == config.ctrl
            && self.alt() == config.alt
            && self.shift() == config.shift
            && self.super_key() == config.super_key
    }

    /// Processes a single evdev key event (`value`: 0 = release, 1 = press, 2 = auto-repeat).
    pub(crate) fn handle_key_event(
        &mut self,
        key: KeyCode,
        value: i32,
        config: &ShortcutConfig,
        enabled: bool,
    ) -> Option<HotkeyEvent> {
        // Ignore auto-repeat (2) and any unexpected values.
        let pressed = match value {
            0 => false,
            1 => true,
            _ => return None,
        };

        self.update_modifier(key, pressed);

        if !enabled {
            if self.combo_active {
                self.combo_active = false;
                self.active_trigger = None;
                return Some(HotkeyEvent::Released);
            }
            return None;
        }

        let target_key = parse_key_name(&config.key);

        if self.combo_active {
            let trigger_released = !pressed && Some(key) == self.active_trigger;
            let required_mod_released = !self.required_modifiers_held(config);
            if trigger_released || required_mod_released {
                self.combo_active = false;
                self.active_trigger = None;
                return Some(HotkeyEvent::Released);
            }
            return None;
        }

        if pressed && Some(key) == target_key && self.exact_modifiers_match(config) {
            self.combo_active = true;
            self.active_trigger = target_key;
            return Some(HotkeyEvent::Pressed);
        }

        None
    }
}

/// Takes the lock that says "this process answers the global shortcut". The autostart daemon and an
/// open window both listen, and without it one press would start two dictations.
fn claim_hotkey(path: &std::path::Path) -> Option<std::fs::File> {
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Background evdev listener that watches Linux keyboard devices for the configured global shortcut.
pub struct HotkeyListener {
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    /// Why the shortcut cannot work yet, for the UI.
    pub warning: Option<String>,
}

impl HotkeyListener {
    /// Starts listening for global shortcuts across all readable keyboard devices.
    pub fn start(
        config: Arc<Mutex<ShortcutConfig>>,
        enabled: Arc<AtomicBool>,
        modifiers_held: Arc<AtomicBool>,
        tx: Sender<HotkeyEvent>,
    ) -> Result<Self> {
        let mut seen = HashSet::new();
        let mut keyboards = Vec::new();
        add_new_keyboards(&mut seen, &mut keyboards);
        // Keep going without a keyboard: at login it may connect after us.
        let warning = keyboards.is_empty().then(|| check_evdev_access().1);

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop_flag);

        let lock_path = crate::config::AppPaths::resolve()?
            .data_dir
            .join("hotkey.lock");
        let mut owner = claim_hotkey(&lock_path);

        let handle = thread::Builder::new()
            .name("vocalize-hotkey".to_string())
            .spawn(move || {
                info!(
                    count = keyboards.len(),
                    "global hotkey listener started"
                );
                let mut state = HotkeyStateMachine::new();
                let mut last_rescan = Instant::now();
                let rescan_interval = Duration::from_secs(2);

                while !stop_thread.load(Ordering::Relaxed) {
                    let mut idx = 0;

                    while idx < keyboards.len() {
                        let read_err = match keyboards[idx].fetch_events() {
                            Ok(events) => {
                                let cfg = config
                                    .lock()
                                    .map(|g| g.clone())
                                    .unwrap_or_default();
                                // Take over once the process that held the shortcut has exited.
                                if owner.is_none() {
                                    owner = claim_hotkey(&lock_path);
                                }
                                let is_enabled =
                                    enabled.load(Ordering::Relaxed) && owner.is_some();

                                for ev in events {
                                    if let EventSummary::Key(_, key_code, value) = ev.destructure()
                                    {
                                        let hotkey_ev = state.handle_key_event(
                                            key_code,
                                            value,
                                            &cfg,
                                            is_enabled,
                                        );
                                        modifiers_held.store(
                                            state.any_os_modifier_held(),
                                            Ordering::Relaxed,
                                        );
                                        if let Some(hotkey_ev) = hotkey_ev {
                                            if tx.send(hotkey_ev).is_err() {
                                                debug!("hotkey event channel closed; stopping listener");
                                                return;
                                            }
                                        }
                                    }
                                }
                                None
                            }
                            Err(err) if err.kind() == ErrorKind::WouldBlock => None,
                            Err(err) => Some(err),
                        };

                        if let Some(err) = read_err {
                            warn!(
                                name = keyboards[idx].name().unwrap_or("<unnamed>"),
                                error = %err,
                                "keyboard device read failed; removing device"
                            );
                            keyboards.remove(idx);
                        } else {
                            idx += 1;
                        }
                    }

                    if last_rescan.elapsed() >= rescan_interval {
                        add_new_keyboards(&mut seen, &mut keyboards);
                        last_rescan = Instant::now();

                        if state.tracked_keys().next().is_some() {
                            let down: Vec<_> = keyboards
                                .iter()
                                .filter_map(|dev| dev.get_key_state().ok())
                                .collect();
                            let cfg = config.lock().map(|g| g.clone()).unwrap_or_default();
                            let released = state.release_lost_keys(
                                |key| down.iter().any(|keys| keys.contains(key)),
                                &cfg,
                                enabled.load(Ordering::Relaxed),
                            );
                            modifiers_held.store(state.any_os_modifier_held(), Ordering::Relaxed);
                            if let Some(released) = released {
                                let _ = tx.send(released);
                            }
                        }
                    }

                    thread::sleep(Duration::from_millis(10));
                }

                info!("global hotkey listener stopped");
            })?;

        Ok(Self {
            stop_flag,
            handle: Some(handle),
            warning,
        })
    }

    /// Stops the background listener thread and waits for it to exit cleanly.
    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_one_claim_holds_the_hotkey() {
        let path = std::env::temp_dir().join(format!("vocalize-TEST-{}.lock", std::process::id()));
        let first = super::claim_hotkey(&path);
        assert!(first.is_some());
        assert!(super::claim_hotkey(&path).is_none());
        drop(first);
        assert!(super::claim_hotkey(&path).is_some());
        let _ = std::fs::remove_file(path);
    }

    use super::*;

    #[test]
    fn parse_key_name_covers_common_keys_case_insensitively() {
        assert_eq!(parse_key_name("Space"), Some(KeyCode::KEY_SPACE));
        assert_eq!(parse_key_name("space"), Some(KeyCode::KEY_SPACE));
        assert_eq!(parse_key_name("  SPACE "), Some(KeyCode::KEY_SPACE));
        assert_eq!(parse_key_name("A"), Some(KeyCode::KEY_A));
        assert_eq!(parse_key_name("z"), Some(KeyCode::KEY_Z));
        assert_eq!(parse_key_name("0"), Some(KeyCode::KEY_0));
        assert_eq!(parse_key_name("9"), Some(KeyCode::KEY_9));
        assert_eq!(parse_key_name("F1"), Some(KeyCode::KEY_F1));
        assert_eq!(parse_key_name("f12"), Some(KeyCode::KEY_F12));
        assert_eq!(parse_key_name("Tab"), Some(KeyCode::KEY_TAB));
        assert_eq!(parse_key_name("Enter"), Some(KeyCode::KEY_ENTER));
        assert_eq!(parse_key_name("Backspace"), Some(KeyCode::KEY_BACKSPACE));
        assert_eq!(parse_key_name("Insert"), Some(KeyCode::KEY_INSERT));
        assert_eq!(parse_key_name("Pause"), Some(KeyCode::KEY_PAUSE));
        assert_eq!(parse_key_name("Escape"), Some(KeyCode::KEY_ESC));
        assert_eq!(parse_key_name("esc"), Some(KeyCode::KEY_ESC));
        assert_eq!(parse_key_name("NotAKey"), None);
    }

    #[test]
    fn all_supported_key_names_parse_validly() {
        let names = supported_key_names();
        assert!(!names.is_empty());
        for name in names {
            assert!(
                parse_key_name(name).is_some(),
                "supported key name '{}' failed to parse",
                name
            );
        }
    }

    #[test]
    fn state_machine_press_repeat_and_release_trigger_key() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = ShortcutConfig::default(); // Ctrl + Alt + Space

        // Modifiers alone do not trigger
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 1, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTALT, 1, &cfg, true), None);

        // Pressing Space activates combo
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_SPACE, 1, &cfg, true),
            Some(HotkeyEvent::Pressed)
        );

        // Auto-repeat events (value == 2) are ignored
        assert_eq!(sm.handle_key_event(KeyCode::KEY_SPACE, 2, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 2, &cfg, true), None);

        // Releasing Space emits Released once
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_SPACE, 0, &cfg, true),
            Some(HotkeyEvent::Released)
        );

        // Subsequent modifier release does not emit a second Released
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTALT, 0, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 0, &cfg, true), None);
    }

    #[test]
    fn state_machine_releases_when_required_modifier_is_released() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = ShortcutConfig::default(); // Ctrl + Alt + Space

        assert_eq!(sm.handle_key_event(KeyCode::KEY_RIGHTCTRL, 1, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_RIGHTALT, 1, &cfg, true), None);
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_SPACE, 1, &cfg, true),
            Some(HotkeyEvent::Pressed)
        );

        // Release Ctrl while Space is still held -> emits Released
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_RIGHTCTRL, 0, &cfg, true),
            Some(HotkeyEvent::Released)
        );

        // Releasing Space afterwards should not emit another Released
        assert_eq!(sm.handle_key_event(KeyCode::KEY_SPACE, 0, &cfg, true), None);
    }

    #[test]
    fn state_machine_ignores_extra_modifiers_and_disabled_state() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = ShortcutConfig::default(); // Ctrl + Alt + Space (no Shift)

        // Holding Shift too should not trigger Ctrl+Alt+Space
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 1, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTALT, 1, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTSHIFT, 1, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_SPACE, 1, &cfg, true), None);

        // Release Shift and Space
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTSHIFT, 0, &cfg, true), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_SPACE, 0, &cfg, true), None);

        // When disabled, pressing Space does not trigger
        assert_eq!(sm.handle_key_event(KeyCode::KEY_SPACE, 1, &cfg, false), None);
        assert_eq!(sm.handle_key_event(KeyCode::KEY_SPACE, 0, &cfg, false), None);

        // Re-enabled while modifiers still tracked -> works immediately
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_SPACE, 1, &cfg, true),
            Some(HotkeyEvent::Pressed)
        );

        // Disabling mid-combo emits Released on next key event
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_SPACE, 0, &cfg, false),
            Some(HotkeyEvent::Released)
        );
    }

    #[test]
    fn state_machine_handles_left_and_right_modifier_overlap() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = ShortcutConfig::default(); // Ctrl + Alt + Space

        sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 1, &cfg, true);
        sm.handle_key_event(KeyCode::KEY_RIGHTCTRL, 1, &cfg, true);
        sm.handle_key_event(KeyCode::KEY_LEFTALT, 1, &cfg, true);
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_SPACE, 1, &cfg, true),
            Some(HotkeyEvent::Pressed)
        );

        // Releasing Left Ctrl while Right Ctrl is still held keeps combo active
        assert_eq!(sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 0, &cfg, true), None);
        // Releasing Right Ctrl now ends the combo
        assert_eq!(
            sm.handle_key_event(KeyCode::KEY_RIGHTCTRL, 0, &cfg, true),
            Some(HotkeyEvent::Released)
        );
    }

    #[test]
    fn keys_of_a_disconnected_keyboard_are_released() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = ShortcutConfig::default(); // Ctrl + Alt + Space
        for key in [KeyCode::KEY_LEFTCTRL, KeyCode::KEY_LEFTALT, KeyCode::KEY_SPACE] {
            sm.handle_key_event(key, 1, &cfg, true);
        }
        assert_eq!(sm.release_lost_keys(|_| true, &cfg, true), None);
        assert!(sm.any_os_modifier_held());
        assert_eq!(
            sm.release_lost_keys(|_| false, &cfg, true),
            Some(HotkeyEvent::Released)
        );
        assert_eq!(sm.tracked_keys().count(), 0);
    }

    #[test]
    fn check_evdev_access_returns_non_empty_detail() {
        let (_ok, detail) = check_evdev_access();
        assert!(!detail.is_empty());
    }

    #[test]
    fn state_machine_tracks_any_os_modifier_held() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = ShortcutConfig::default();
        assert!(!sm.any_os_modifier_held());
        sm.handle_key_event(KeyCode::KEY_LEFTSHIFT, 1, &cfg, true);
        assert!(!sm.any_os_modifier_held());
        sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 1, &cfg, true);
        assert!(sm.any_os_modifier_held());
        sm.handle_key_event(KeyCode::KEY_LEFTALT, 1, &cfg, true);
        assert!(sm.any_os_modifier_held());
        sm.handle_key_event(KeyCode::KEY_LEFTCTRL, 0, &cfg, true);
        assert!(sm.any_os_modifier_held());
        sm.handle_key_event(KeyCode::KEY_LEFTALT, 0, &cfg, true);
        assert!(!sm.any_os_modifier_held());
    }
}
}

#[cfg(target_os = "linux")]
pub use linux_hotkey::*;

#[cfg(target_os = "windows")]
pub use crate::windows_backend::{
    WinHotkeyListener as HotkeyListener, check_hotkey_access as check_evdev_access,
};

#[cfg(target_os = "windows")]
pub fn supported_key_names() -> &'static [&'static str] {
    &[
        "Space", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P",
        "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7",
        "8", "9", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "Tab",
        "Enter", "Backspace", "Insert", "Pause", "Escape",
    ]
}
