#[cfg(target_os = "linux")]
mod linux_injector {
use crate::hotkey::{check_evdev_access, VIRTUAL_KEYBOARD_NAME};
use crate::types::{InjectionMode, SystemDiagnostics};
use anyhow::{anyhow, Context, Result};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode};
use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use tracing::{debug, info, warn};

const UINPUT_PATH: &str = "/dev/uinput";

/// Checks whether `/dev/uinput` can be opened for reading and writing.
pub fn check_uinput_access() -> (bool, String) {
    match OpenOptions::new().read(true).write(true).open(UINPUT_PATH) {
        Ok(_) => (true, format!("{UINPUT_PATH} is readable and writable")),
        Err(err) => (
            false,
            format!(
                "Cannot open {UINPUT_PATH} ({err}). Ensure the uinput kernel module is loaded \
                 and your user has read/write permission (e.g. via a udev rule for group 'input')."
            ),
        ),
    }
}

/// Checks whether a command binary exists and is executable in `PATH`.
fn command_exists(name: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if let Ok(meta) = candidate.metadata() {
            if meta.is_file() && (meta.permissions().mode() & 0o111 != 0) {
                return true;
            }
        }
    }
    false
}

/// Returns true when running inside a Wayland session.
fn is_wayland_session() -> bool {
    env::var_os("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

/// Detects the available Linux clipboard CLI tool (`wl-copy`, `xclip`, or `xsel`).
pub fn detect_clipboard_tool() -> String {
    let candidates: &[&str] = if is_wayland_session() {
        &["wl-copy", "xclip", "xsel"]
    } else {
        &["xclip", "xsel", "wl-copy"]
    };

    for &tool in candidates {
        if command_exists(tool) {
            return tool.to_string();
        }
    }

    "none (install wl-clipboard or xclip)".to_string()
}

/// Gathers host Linux diagnostics for evdev, uinput, audio backend, and clipboard tooling.
pub fn gather_diagnostics(audio_backend: String) -> SystemDiagnostics {
    let (evdev_accessible, evdev_detail) = check_evdev_access();
    let (uinput_accessible, uinput_detail) = check_uinput_access();
    let clipboard_tool = detect_clipboard_tool();

    SystemDiagnostics {
        evdev_accessible,
        evdev_detail,
        uinput_accessible,
        uinput_detail,
        audio_backend,
        clipboard_tool,
    }
}

/// Maps a printable ASCII character (plus `\n` and `\t`) to an `(evdev::KeyCode, shift)` pair
/// assuming a standard US QWERTY keyboard layout.
pub fn char_to_key(ch: char) -> Option<(KeyCode, bool)> {
    let pair = match ch {
        'a' => (KeyCode::KEY_A, false),
        'b' => (KeyCode::KEY_B, false),
        'c' => (KeyCode::KEY_C, false),
        'd' => (KeyCode::KEY_D, false),
        'e' => (KeyCode::KEY_E, false),
        'f' => (KeyCode::KEY_F, false),
        'g' => (KeyCode::KEY_G, false),
        'h' => (KeyCode::KEY_H, false),
        'i' => (KeyCode::KEY_I, false),
        'j' => (KeyCode::KEY_J, false),
        'k' => (KeyCode::KEY_K, false),
        'l' => (KeyCode::KEY_L, false),
        'm' => (KeyCode::KEY_M, false),
        'n' => (KeyCode::KEY_N, false),
        'o' => (KeyCode::KEY_O, false),
        'p' => (KeyCode::KEY_P, false),
        'q' => (KeyCode::KEY_Q, false),
        'r' => (KeyCode::KEY_R, false),
        's' => (KeyCode::KEY_S, false),
        't' => (KeyCode::KEY_T, false),
        'u' => (KeyCode::KEY_U, false),
        'v' => (KeyCode::KEY_V, false),
        'w' => (KeyCode::KEY_W, false),
        'x' => (KeyCode::KEY_X, false),
        'y' => (KeyCode::KEY_Y, false),
        'z' => (KeyCode::KEY_Z, false),

        'A' => (KeyCode::KEY_A, true),
        'B' => (KeyCode::KEY_B, true),
        'C' => (KeyCode::KEY_C, true),
        'D' => (KeyCode::KEY_D, true),
        'E' => (KeyCode::KEY_E, true),
        'F' => (KeyCode::KEY_F, true),
        'G' => (KeyCode::KEY_G, true),
        'H' => (KeyCode::KEY_H, true),
        'I' => (KeyCode::KEY_I, true),
        'J' => (KeyCode::KEY_J, true),
        'K' => (KeyCode::KEY_K, true),
        'L' => (KeyCode::KEY_L, true),
        'M' => (KeyCode::KEY_M, true),
        'N' => (KeyCode::KEY_N, true),
        'O' => (KeyCode::KEY_O, true),
        'P' => (KeyCode::KEY_P, true),
        'Q' => (KeyCode::KEY_Q, true),
        'R' => (KeyCode::KEY_R, true),
        'S' => (KeyCode::KEY_S, true),
        'T' => (KeyCode::KEY_T, true),
        'U' => (KeyCode::KEY_U, true),
        'V' => (KeyCode::KEY_V, true),
        'W' => (KeyCode::KEY_W, true),
        'X' => (KeyCode::KEY_X, true),
        'Y' => (KeyCode::KEY_Y, true),
        'Z' => (KeyCode::KEY_Z, true),

        '0' => (KeyCode::KEY_0, false),
        '1' => (KeyCode::KEY_1, false),
        '2' => (KeyCode::KEY_2, false),
        '3' => (KeyCode::KEY_3, false),
        '4' => (KeyCode::KEY_4, false),
        '5' => (KeyCode::KEY_5, false),
        '6' => (KeyCode::KEY_6, false),
        '7' => (KeyCode::KEY_7, false),
        '8' => (KeyCode::KEY_8, false),
        '9' => (KeyCode::KEY_9, false),

        '!' => (KeyCode::KEY_1, true),
        '@' => (KeyCode::KEY_2, true),
        '#' => (KeyCode::KEY_3, true),
        '$' => (KeyCode::KEY_4, true),
        '%' => (KeyCode::KEY_5, true),
        '^' => (KeyCode::KEY_6, true),
        '&' => (KeyCode::KEY_7, true),
        '*' => (KeyCode::KEY_8, true),
        '(' => (KeyCode::KEY_9, true),
        ')' => (KeyCode::KEY_0, true),

        ' ' => (KeyCode::KEY_SPACE, false),
        '\n' => (KeyCode::KEY_ENTER, false),
        '\t' => (KeyCode::KEY_TAB, false),

        '-' => (KeyCode::KEY_MINUS, false),
        '_' => (KeyCode::KEY_MINUS, true),
        '=' => (KeyCode::KEY_EQUAL, false),
        '+' => (KeyCode::KEY_EQUAL, true),
        '[' => (KeyCode::KEY_LEFTBRACE, false),
        '{' => (KeyCode::KEY_LEFTBRACE, true),
        ']' => (KeyCode::KEY_RIGHTBRACE, false),
        '}' => (KeyCode::KEY_RIGHTBRACE, true),
        '\\' => (KeyCode::KEY_BACKSLASH, false),
        '|' => (KeyCode::KEY_BACKSLASH, true),
        ';' => (KeyCode::KEY_SEMICOLON, false),
        ':' => (KeyCode::KEY_SEMICOLON, true),
        '\'' => (KeyCode::KEY_APOSTROPHE, false),
        '"' => (KeyCode::KEY_APOSTROPHE, true),
        '`' => (KeyCode::KEY_GRAVE, false),
        '~' => (KeyCode::KEY_GRAVE, true),
        ',' => (KeyCode::KEY_COMMA, false),
        '<' => (KeyCode::KEY_COMMA, true),
        '.' => (KeyCode::KEY_DOT, false),
        '>' => (KeyCode::KEY_DOT, true),
        '/' => (KeyCode::KEY_SLASH, false),
        '?' => (KeyCode::KEY_SLASH, true),

        _ => return None,
    };
    Some(pair)
}

/// Builds the full key capability set registered on the virtual uinput keyboard.
fn virtual_keyboard_keys() -> AttributeSet<KeyCode> {
    let mut keys = AttributeSet::<KeyCode>::new();
    let all = [
        KeyCode::KEY_A,
        KeyCode::KEY_B,
        KeyCode::KEY_C,
        KeyCode::KEY_D,
        KeyCode::KEY_E,
        KeyCode::KEY_F,
        KeyCode::KEY_G,
        KeyCode::KEY_H,
        KeyCode::KEY_I,
        KeyCode::KEY_J,
        KeyCode::KEY_K,
        KeyCode::KEY_L,
        KeyCode::KEY_M,
        KeyCode::KEY_N,
        KeyCode::KEY_O,
        KeyCode::KEY_P,
        KeyCode::KEY_Q,
        KeyCode::KEY_R,
        KeyCode::KEY_S,
        KeyCode::KEY_T,
        KeyCode::KEY_U,
        KeyCode::KEY_V,
        KeyCode::KEY_W,
        KeyCode::KEY_X,
        KeyCode::KEY_Y,
        KeyCode::KEY_Z,
        KeyCode::KEY_0,
        KeyCode::KEY_1,
        KeyCode::KEY_2,
        KeyCode::KEY_3,
        KeyCode::KEY_4,
        KeyCode::KEY_5,
        KeyCode::KEY_6,
        KeyCode::KEY_7,
        KeyCode::KEY_8,
        KeyCode::KEY_9,
        KeyCode::KEY_SPACE,
        KeyCode::KEY_ENTER,
        KeyCode::KEY_TAB,
        KeyCode::KEY_BACKSPACE,
        KeyCode::KEY_MINUS,
        KeyCode::KEY_EQUAL,
        KeyCode::KEY_LEFTBRACE,
        KeyCode::KEY_RIGHTBRACE,
        KeyCode::KEY_BACKSLASH,
        KeyCode::KEY_SEMICOLON,
        KeyCode::KEY_APOSTROPHE,
        KeyCode::KEY_GRAVE,
        KeyCode::KEY_COMMA,
        KeyCode::KEY_DOT,
        KeyCode::KEY_SLASH,
        KeyCode::KEY_LEFTSHIFT,
        KeyCode::KEY_LEFTCTRL,
    ];
    for key in all {
        keys.insert(key);
    }
    keys
}

#[inline]
fn key_event(key: KeyCode, pressed: bool) -> InputEvent {
    InputEvent::new(EventType::KEY.0, key.code(), i32::from(pressed))
}

/// System-wide text injector supporting direct Linux uinput typing and clipboard paste fallback.
pub struct TextInjector {
    virtual_kb: Option<VirtualDevice>,
}

impl Default for TextInjector {
    fn default() -> Self {
        Self::new()
    }
}

impl TextInjector {
    /// Creates a new `TextInjector`. The underlying uinput virtual keyboard is created lazily
    /// on first injection attempt.
    pub fn new() -> Self {
        Self { virtual_kb: None }
    }

    /// Lazily creates and returns the virtual uinput keyboard device.
    fn ensure_virtual_keyboard(&mut self) -> Result<&mut VirtualDevice> {
        if self.virtual_kb.is_none() {
            let keys = virtual_keyboard_keys();
            let dev = VirtualDevice::builder()
                .context("failed to open /dev/uinput")?
                .name(VIRTUAL_KEYBOARD_NAME)
                .with_keys(&keys)
                .context("failed to register key capabilities on virtual keyboard")?
                .build()
                .context("failed to create virtual uinput keyboard")?;

            // Give Wayland/X11/libinput time to register the new virtual keyboard before typing.
            thread::sleep(Duration::from_millis(150));
            info!("initialized virtual uinput keyboard");
            self.virtual_kb = Some(dev);
        }

        Ok(self
            .virtual_kb
            .as_mut()
            .expect("virtual_kb was just initialized"))
    }

    /// Types text directly as virtual keyboard events via uinput, skipping non-ASCII characters.
    fn type_via_uinput(&mut self, text: &str) -> Result<()> {
        let kb = self.ensure_virtual_keyboard()?;
        for ch in text.chars() {
            let Some((key, shift)) = char_to_key(ch) else {
                debug!(?ch, "skipping character not representable via direct uinput");
                continue;
            };

            if shift {
                kb.emit(&[key_event(KeyCode::KEY_LEFTSHIFT, true)])
                    .context("failed to emit shift press")?;
                thread::sleep(Duration::from_millis(2));
            }

            kb.emit(&[key_event(key, true)])
                .context("failed to emit key press")?;
            thread::sleep(Duration::from_millis(2));
            kb.emit(&[key_event(key, false)])
                .context("failed to emit key release")?;

            if shift {
                thread::sleep(Duration::from_millis(2));
                kb.emit(&[key_event(KeyCode::KEY_LEFTSHIFT, false)])
                    .context("failed to emit shift release")?;
            }

            thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }

    /// Copies `text` to the system clipboard using `wl-copy`, `xclip`, or `xsel`.
    fn copy_to_clipboard(&self, text: &str) -> Result<()> {
        let attempts: &[(&str, &[&str])] = if is_wayland_session() {
            &[
                ("wl-copy", &[]),
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
            ]
        } else {
            &[
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
                ("wl-copy", &[]),
            ]
        };

        let mut last_err = None;
        for &(cmd, args) in attempts {
            if !command_exists(cmd) {
                continue;
            }
            match Command::new(cmd)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    if let Some(mut stdin) = child.stdin.take() {
                        if let Err(err) = stdin.write_all(text.as_bytes()) {
                            last_err = Some(anyhow!("failed writing to {cmd}: {err}"));
                            let _ = child.kill();
                            continue;
                        }
                    }
                    match child.wait() {
                        Ok(status) if status.success() => {
                            debug!(tool = cmd, "copied text to clipboard");
                            return Ok(());
                        }
                        Ok(status) => {
                            last_err = Some(anyhow!("{cmd} exited with status {status}"));
                        }
                        Err(err) => {
                            last_err = Some(anyhow!("failed waiting for {cmd}: {err}"));
                        }
                    }
                }
                Err(err) => {
                    last_err = Some(anyhow!("failed to spawn {cmd}: {err}"));
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            anyhow!("no clipboard tool available (install wl-clipboard or xclip)")
        }))
    }

    /// Sends `Ctrl+V` via uinput, falling back to `xdotool key ctrl+v` if uinput is unavailable.
    fn send_ctrl_v(&mut self) -> Result<()> {
        match self.ensure_virtual_keyboard() {
            Ok(kb) => {
                kb.emit(&[key_event(KeyCode::KEY_LEFTCTRL, true)])
                    .context("failed to press Ctrl")?;
                thread::sleep(Duration::from_millis(5));
                kb.emit(&[key_event(KeyCode::KEY_V, true)])
                    .context("failed to press V")?;
                thread::sleep(Duration::from_millis(10));
                kb.emit(&[key_event(KeyCode::KEY_V, false)])
                    .context("failed to release V")?;
                thread::sleep(Duration::from_millis(5));
                kb.emit(&[key_event(KeyCode::KEY_LEFTCTRL, false)])
                    .context("failed to release Ctrl")?;
                Ok(())
            }
            Err(uinput_err) => {
                warn!(
                    error = %uinput_err,
                    "uinput unavailable for Ctrl+V; trying xdotool fallback"
                );
                if !command_exists("xdotool") {
                    return Err(anyhow!(
                        "uinput unavailable ({uinput_err}) and xdotool is not installed"
                    ));
                }
                let status = Command::new("xdotool")
                    .args(["key", "--clearmodifiers", "ctrl+v"])
                    .status()
                    .context("failed to run xdotool key ctrl+v")?;
                if status.success() {
                    Ok(())
                } else {
                    Err(anyhow!("xdotool exited with status {status}"))
                }
            }
        }
    }

    /// Copies `text` to the clipboard and triggers a `Ctrl+V` paste into the focused app.
    fn inject_via_clipboard(&mut self, text: &str) -> Result<()> {
        self.copy_to_clipboard(text)?;
        // Allow clipboard ownership to settle before sending Ctrl+V.
        thread::sleep(Duration::from_millis(25));
        self.send_ctrl_v()
    }

    /// Injects `text` into the currently focused application using the requested `InjectionMode`.
    pub fn inject_text(&mut self, text: &str, mode: InjectionMode) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }

        match mode {
            InjectionMode::DirectUinput => self.type_via_uinput(text),
            InjectionMode::ClipboardPaste => self.inject_via_clipboard(text),
            InjectionMode::SmartAuto => {
                let all_mappable_ascii =
                    text.is_ascii() && text.chars().all(|ch| char_to_key(ch).is_some());
                if all_mappable_ascii {
                    match self.type_via_uinput(text) {
                        Ok(()) => Ok(()),
                        Err(err) => {
                            warn!(
                                error = %err,
                                "direct uinput injection failed; falling back to clipboard paste"
                            );
                            self.inject_via_clipboard(text)
                        }
                    }
                } else {
                    self.inject_via_clipboard(text)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_to_key_maps_all_printable_ascii_plus_newline_and_tab() {
        for byte in 0x20u8..=0x7Eu8 {
            let ch = byte as char;
            assert!(
                char_to_key(ch).is_some(),
                "printable ASCII character {:?} (0x{:02X}) was not mapped",
                ch,
                byte
            );
        }
        assert_eq!(char_to_key('\n'), Some((KeyCode::KEY_ENTER, false)));
        assert_eq!(char_to_key('\t'), Some((KeyCode::KEY_TAB, false)));
    }

    #[test]
    fn char_to_key_handles_shift_for_letters_digits_and_punctuation() {
        assert_eq!(char_to_key('a'), Some((KeyCode::KEY_A, false)));
        assert_eq!(char_to_key('A'), Some((KeyCode::KEY_A, true)));
        assert_eq!(char_to_key('z'), Some((KeyCode::KEY_Z, false)));
        assert_eq!(char_to_key('Z'), Some((KeyCode::KEY_Z, true)));
        assert_eq!(char_to_key('0'), Some((KeyCode::KEY_0, false)));
        assert_eq!(char_to_key(')'), Some((KeyCode::KEY_0, true)));
        assert_eq!(char_to_key('1'), Some((KeyCode::KEY_1, false)));
        assert_eq!(char_to_key('!'), Some((KeyCode::KEY_1, true)));
        assert_eq!(char_to_key('-'), Some((KeyCode::KEY_MINUS, false)));
        assert_eq!(char_to_key('_'), Some((KeyCode::KEY_MINUS, true)));
        assert_eq!(char_to_key('.'), Some((KeyCode::KEY_DOT, false)));
        assert_eq!(char_to_key('>'), Some((KeyCode::KEY_DOT, true)));
        assert_eq!(char_to_key('/'), Some((KeyCode::KEY_SLASH, false)));
        assert_eq!(char_to_key('?'), Some((KeyCode::KEY_SLASH, true)));
        assert_eq!(char_to_key('\''), Some((KeyCode::KEY_APOSTROPHE, false)));
        assert_eq!(char_to_key('"'), Some((KeyCode::KEY_APOSTROPHE, true)));
    }

    #[test]
    fn char_to_key_returns_none_for_unicode_and_control_chars() {
        assert_eq!(char_to_key('é'), None);
        assert_eq!(char_to_key('Ж'), None);
        assert_eq!(char_to_key('🚀'), None);
        assert_eq!(char_to_key('\x00'), None);
        assert_eq!(char_to_key('\x1B'), None);
    }

    #[test]
    fn virtual_keyboard_keys_includes_every_char_to_key_code_and_modifiers() {
        let keys = virtual_keyboard_keys();
        assert!(keys.contains(KeyCode::KEY_LEFTSHIFT));
        assert!(keys.contains(KeyCode::KEY_LEFTCTRL));
        assert!(keys.contains(KeyCode::KEY_V));

        for byte in 0x20u8..=0x7Eu8 {
            let (code, _) = char_to_key(byte as char).unwrap();
            assert!(
                keys.contains(code),
                "virtual keyboard missing key {:?} for char {:?}",
                code,
                byte as char
            );
        }
    }

    #[test]
    fn diagnostics_populates_fields() {
        let diag = gather_diagnostics("PipeWire (parec)".to_string());
        assert_eq!(diag.audio_backend, "PipeWire (parec)");
        assert!(!diag.evdev_detail.is_empty());
        assert!(!diag.uinput_detail.is_empty());
        assert!(!diag.clipboard_tool.is_empty());
    }

    #[test]
    fn inject_empty_text_is_noop() {
        let mut injector = TextInjector::new();
        assert!(injector.inject_text("", InjectionMode::SmartAuto).is_ok());
        assert!(injector.inject_text("", InjectionMode::DirectUinput).is_ok());
        assert!(injector
            .inject_text("", InjectionMode::ClipboardPaste)
            .is_ok());
    }
}
}

#[cfg(target_os = "linux")]
pub use linux_injector::*;

#[cfg(target_os = "windows")]
pub use crate::windows_backend::{
    check_injector_access as check_uinput_access, detect_clipboard_tool, gather_diagnostics,
};

#[cfg(target_os = "windows")]
pub struct TextInjector;

#[cfg(target_os = "windows")]
impl Default for TextInjector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "windows")]
impl TextInjector {
    pub fn new() -> Self {
        Self
    }

    pub fn inject_text(&mut self, text: &str, mode: crate::types::InjectionMode) -> anyhow::Result<()> {
        crate::windows_backend::inject_text(text, mode)
    }
}
