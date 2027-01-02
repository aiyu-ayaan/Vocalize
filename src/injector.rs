/// Computes strictly left-to-right append-only text to type for newly stabilized interim words.
///
/// A word at index `i >= already_typed.len()` is considered stable when:
/// 1. At least one following word exists (`i + 1 < cur_words.len()`), so word `i` is no longer mid-speech.
/// 2. `prev_words[i]` matched `cur_words[i]` (case-insensitively), confirming TinyASR settled on it.
///
/// Returns `(append_text, newly_typed_words)` — never emits backspaces, preventing text flickering.
pub fn compute_stable_append(
    already_typed: &[String],
    prev_words: &[String],
    cur_text: &str,
) -> (String, Vec<String>) {
    let cur_words: Vec<&str> = cur_text.split_whitespace().collect();
    let mut out = String::new();
    let mut added = Vec::new();
    let mut idx = already_typed.len();

    while idx + 1 < cur_words.len() {
        let cur = cur_words[idx];
        let confirmed = prev_words
            .get(idx)
            .is_some_and(|p| p.eq_ignore_ascii_case(cur));
        if !confirmed {
            break;
        }
        if !already_typed.is_empty() || !added.is_empty() {
            out.push(' ');
        }
        out.push_str(cur);
        added.push(cur.to_string());
        idx += 1;
    }

    (out, added)
}

/// Computes the strictly left-to-right remainder to append when TinyASR commits a finalized phrase
/// after `already_typed` words were already streamed in place.
///
/// Never backspaces or deletes existing text. If the last already-typed word only gained trailing
/// punctuation (e.g. `"test"` -> `"test."`), appends just the punctuation suffix.
pub fn compute_commit_remainder(
    already_typed: &[String],
    final_text: &str,
    trailing_space: bool,
) -> String {
    let final_words: Vec<&str> = final_text.split_whitespace().collect();
    if final_words.is_empty() {
        return String::new();
    }

    let mut out = String::new();

    if already_typed.is_empty() {
        out.push_str(&final_words.join(" "));
    } else {
        let typed_len = resume_index(already_typed, &final_words, already_typed.len());
        // Check if the last already-typed word gained trailing punctuation in the final commit.
        if let (Some(last_typed), Some(&corresponding)) =
            (already_typed.last(), final_words.get(typed_len - 1))
        {
            if corresponding.len() > last_typed.len()
                && corresponding
                    .get(..last_typed.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(last_typed))
            {
                let suffix = &corresponding[last_typed.len()..];
                if suffix.chars().all(|c| !c.is_alphanumeric()) {
                    out.push_str(suffix);
                }
            }
        }

        if final_words.len() > typed_len {
            for &word in &final_words[typed_len..] {
                out.push(' ');
                out.push_str(word);
            }
        }
    }

    if trailing_space
        && (!out.is_empty() || !already_typed.is_empty())
        && !final_text.trim_end().ends_with(crate::types::is_spaceless)
    {
        out.push(' ');
    }
    out
}

fn same_word(a: &str, b: &str) -> bool {
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    bare(a) == bare(b)
}

/// Finds where `words` continues after `done`, for when a revision changed the number of words
/// ("going to" -> "gonna"). Looks around `expected` for the last two words of `done`, then right
/// beside it for the last one, and returns `expected` when neither is there.
fn resume_index<A: AsRef<str>, B: AsRef<str>>(done: &[A], words: &[B], expected: usize) -> usize {
    let ends_with = |count: usize, shifts: &[isize]| {
        let tail = &done[done.len().checked_sub(count)?..];
        shifts
            .iter()
            .filter_map(|&shift| expected.checked_add_signed(shift))
            .filter(|&end| end >= count && end <= words.len())
            .find(|&end| {
                let found = &words[end - count..end];
                tail.iter().zip(found).all(|(a, b)| same_word(a.as_ref(), b.as_ref()))
            })
    };
    ends_with(2, &[0, -1, 1, -2, 2, -3, 3])
        .or_else(|| ends_with(1, &[0, -1, 1]))
        .unwrap_or(expected)
}

/// Tracks which words live typing has already put on screen, so none is typed twice or skipped.
#[derive(Debug, Default)]
pub struct LiveTyper {
    typed: Vec<String>,
    prev: Vec<String>,
    /// `typed` was carried over from before the last commit and is not yet seen in the new text.
    carried: bool,
}

impl LiveTyper {
    /// Text to type now for an interim hypothesis, and its words for [`Self::accept`].
    /// `confirmed`: the engine's interims are reliable, no second pass is needed.
    pub fn interim(&mut self, text: &str, confirmed: bool) -> (String, Vec<String>) {
        let cur: Vec<String> = text.split_whitespace().map(str::to_string).collect();
        let mut out = self.drop_stale_carry(&cur);
        if confirmed {
            self.prev.clone_from(&cur);
        }
        let (append, added) = compute_stable_append(&self.typed, &self.prev, text);
        out.push_str(&append);
        self.prev = cur;
        (out, added)
    }

    /// Records that the words returned by [`Self::interim`] were typed.
    pub fn accept(&mut self, added: Vec<String>) {
        self.typed.extend(added);
    }

    /// Text still to type for a finalized phrase.
    ///
    /// TinyASR often finalizes a sentence after words of the next one were already typed. With
    /// `continues`, those words are kept as the start of the next phrase.
    pub fn commit(&mut self, text: &str, trailing_space: bool, continues: bool) -> String {
        let finals: Vec<String> = text.split_whitespace().map(str::to_string).collect();
        if finals.is_empty() {
            return String::new();
        }
        let mut out = self.drop_stale_carry(&finals);
        self.prev.clear();
        if continues && self.typed.len() > finals.len() {
            let end = resume_index(&finals, &self.typed, finals.len());
            if end < self.typed.len() {
                self.typed.drain(..end);
                self.carried = true;
                return out;
            }
        }
        out.push_str(&compute_commit_remainder(&self.typed, text, trailing_space));
        self.typed.clear();
        out
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Carried words that the new text does not contain were revised away; they must not hide
    /// its first words. Returns the space that separates the two.
    fn drop_stale_carry(&mut self, cur: &[String]) -> String {
        if cur.is_empty() || !std::mem::take(&mut self.carried) {
            return String::new();
        }
        if self.typed.iter().zip(cur).any(|(a, b)| same_word(a, b)) {
            return String::new();
        }
        self.typed.clear();
        " ".to_string()
    }
}

#[cfg(test)]
mod live_typer_tests {
    use super::LiveTyper;

    fn run(steps: &[(&str, bool)], continues: bool) -> String {
        let mut typer = LiveTyper::default();
        let mut screen = String::new();
        for &(text, commit) in steps {
            if commit {
                screen += &typer.commit(text, true, continues);
            } else {
                let (out, added) = typer.interim(text, false);
                screen += &out;
                typer.accept(added);
            }
        }
        screen
    }

    #[test]
    fn words_typed_past_a_commit_are_not_repeated() {
        let steps = [
            ("for you. Ask what you", false),
            ("for you. Ask what you can", false),
            ("For you.", true),
            ("Ask what you can do", false),
            ("Ask what you can do for", false),
            ("Ask what you can do for it.", true),
        ];
        assert_eq!(run(&steps, true), "for you. Ask what you can do for it. ");
    }

    #[test]
    fn words_revised_away_do_not_hide_the_next_phrase() {
        let steps = [
            ("one two three four", false),
            ("one two three four", false),
            ("One two.", true),
            ("Hello there.", true),
        ];
        assert_eq!(run(&steps, true), "one two three Hello there. ");
        // A batch engine commits its whole chunk, so nothing may be carried over.
        assert_eq!(run(&steps, false), "one two three Hello there. ");
    }

    #[test]
    fn a_changed_word_count_neither_repeats_nor_skips() {
        let steps = [
            ("i am going to go home now", false),
            ("i am going to go home now", false),
            ("I am gonna go home now please.", true),
        ];
        assert_eq!(run(&steps, true), "i am going to go home now please. ");

        let steps = [
            ("the mover or our big", false),
            ("the mover or our big", false),
            ("The mover, our sophisticated module.", true),
        ];
        assert_eq!(run(&steps, true), "the mover or our sophisticated module. ");
    }
}

#[cfg(target_os = "linux")]
mod linux_injector {
use crate::hotkey::{check_evdev_access, is_keyboard_device, VIRTUAL_KEYBOARD_NAME};
use crate::types::{InjectionMode, SystemDiagnostics};
use anyhow::{anyhow, Context, Result};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode, LedCode};
use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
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

/// OS-shortcut modifier keys that must NEVER be physically held while emitting virtual keystrokes.
const OS_MODIFIER_KEYS: &[KeyCode] = &[
    KeyCode::KEY_LEFTCTRL,
    KeyCode::KEY_RIGHTCTRL,
    KeyCode::KEY_LEFTALT,
    KeyCode::KEY_RIGHTALT,
    KeyCode::KEY_LEFTMETA,
    KeyCode::KEY_RIGHTMETA,
];

/// System-wide text injector supporting direct Linux uinput typing and clipboard paste fallback.
pub struct TextInjector {
    virtual_kb: Option<VirtualDevice>,
    physical_kbs: Option<Vec<Device>>,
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
        Self {
            virtual_kb: None,
            physical_kbs: None,
        }
    }

    /// Queries the Linux kernel (`EVIOCGKEY`) across all readable physical keyboards to check
    /// whether Ctrl, Alt, or Super is physically held right now.
    fn any_kernel_os_modifier_held(&mut self) -> bool {
        self.physical_keyboards().iter().any(|dev| {
            dev.get_key_state()
                .is_ok_and(|state| OS_MODIFIER_KEYS.iter().any(|&k| state.contains(k)))
        })
    }

    fn physical_keyboards(&mut self) -> &[Device] {
        self.physical_kbs.get_or_insert_with(|| {
            evdev::enumerate()
                .filter_map(|(_, dev)| is_keyboard_device(&dev).then_some(dev))
                .collect()
        })
    }

    /// With Caps Lock on, the desktop swaps the case of our letters too.
    fn caps_lock_on(&mut self) -> bool {
        self.physical_keyboards().iter().any(|dev| {
            dev.get_led_state()
                .is_ok_and(|leds| leds.contains(LedCode::LED_CAPSL))
        })
    }

    /// Blocks until neither the hotkey listener atomic nor the kernel reports Ctrl/Alt/Super held.
    /// Returns an error if modifiers remain held past `timeout` so we NEVER emit a keystroke
    /// that could trigger an OS shortcut (e.g. Ctrl+Alt+T or Ctrl+Alt+L).
    fn wait_until_modifiers_clear(
        &mut self,
        modifiers_held: &AtomicBool,
        timeout: Duration,
    ) -> Result<()> {
        let start = Instant::now();
        while modifiers_held.load(Ordering::Relaxed) || self.any_kernel_os_modifier_held() {
            if start.elapsed() >= timeout {
                return Err(anyhow!(
                    "aborted text injection because Ctrl/Alt/Super remained physically held"
                ));
            }
            // Long enough for the display server to finish processing the modifier key-up.
            thread::sleep(Duration::from_millis(40));
        }
        Ok(())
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
    /// Checks kernel modifier state before EVERY character so pressing Ctrl/Alt/Super mid-sentence
    /// can never combine with an injected key to trigger an OS shortcut.
    /// On error, `typed` is the number of bytes of `text` that were already typed.
    fn type_via_uinput(
        &mut self,
        text: &str,
        modifiers_held: &AtomicBool,
        typed: &mut usize,
    ) -> Result<()> {
        self.ensure_virtual_keyboard()?;
        let caps_lock = self.caps_lock_on();
        for (at, ch) in text.char_indices() {
            *typed = at;
            let Some((key, shift)) = char_to_key(ch) else {
                debug!(?ch, "skipping character not representable via direct uinput");
                continue;
            };

            self.wait_until_modifiers_clear(modifiers_held, Duration::from_secs(3))?;

            if let Err(err) = self.tap(key, shift ^ (caps_lock && ch.is_ascii_alphabetic())) {
                // Closing the device makes the kernel release any key it still holds down.
                self.virtual_kb = None;
                return Err(err).context("failed to emit keystroke");
            }
        }
        Ok(())
    }

    fn tap(&mut self, key: KeyCode, shift: bool) -> std::io::Result<()> {
        let kb = self
            .virtual_kb
            .as_mut()
            .expect("virtual_kb was initialized");
        let pause = || thread::sleep(Duration::from_millis(2));
        if shift {
            kb.emit(&[key_event(KeyCode::KEY_LEFTSHIFT, true)])?;
            pause();
        }
        kb.emit(&[key_event(key, true)])?;
        pause();
        kb.emit(&[key_event(key, false)])?;
        if shift {
            pause();
            kb.emit(&[key_event(KeyCode::KEY_LEFTSHIFT, false)])?;
        }
        pause();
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
    fn send_ctrl_v(&mut self, modifiers_held: &AtomicBool) -> Result<()> {
        self.wait_until_modifiers_clear(modifiers_held, Duration::from_secs(3))?;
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
    fn inject_via_clipboard(&mut self, text: &str, modifiers_held: &AtomicBool) -> Result<()> {
        self.copy_to_clipboard(text)?;
        // Allow clipboard ownership to settle before sending Ctrl+V.
        thread::sleep(Duration::from_millis(25));
        self.send_ctrl_v(modifiers_held)
    }

    /// Erases `backspaces` characters via `KEY_BACKSPACE` and then types `suffix` via `uinput`.
    /// Checks kernel modifier state before every keystroke so OS shortcuts cannot fire.
    pub fn apply_live_diff(
        &mut self,
        backspaces: usize,
        suffix: &str,
        modifiers_held: &AtomicBool,
    ) -> Result<()> {
        if backspaces == 0 && suffix.is_empty() {
            return Ok(());
        }
        self.ensure_virtual_keyboard()?;
        for _ in 0..backspaces {
            self.wait_until_modifiers_clear(modifiers_held, Duration::from_secs(2))?;
            let kb = self
                .virtual_kb
                .as_mut()
                .expect("virtual_kb was initialized");
            kb.emit(&[key_event(KeyCode::KEY_BACKSPACE, true)])
                .context("failed to emit backspace press")?;
            thread::sleep(Duration::from_millis(2));
            kb.emit(&[key_event(KeyCode::KEY_BACKSPACE, false)])
                .context("failed to emit backspace release")?;
            thread::sleep(Duration::from_millis(2));
        }
        if !suffix.is_empty() {
            self.type_via_uinput(suffix, modifiers_held, &mut 0)?;
        }
        Ok(())
    }

    /// Injects `text` into the currently focused application using the requested `InjectionMode`.
    pub fn inject_text(
        &mut self,
        text: &str,
        mode: InjectionMode,
        modifiers_held: &AtomicBool,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }

        match mode {
            InjectionMode::DirectUinput => self.type_via_uinput(text, modifiers_held, &mut 0),
            InjectionMode::ClipboardPaste => self.inject_via_clipboard(text, modifiers_held),
            InjectionMode::SmartAuto => {
                // Always prefer direct uinput for all printable ASCII (regardless of length) so
                // terminals and CLIs where Ctrl+V means image-paste or literal-next work cleanly.
                let all_mappable_ascii =
                    text.is_ascii() && text.chars().all(|ch| char_to_key(ch).is_some());
                if all_mappable_ascii {
                    let mut typed = 0;
                    match self.type_via_uinput(text, modifiers_held, &mut typed) {
                        Ok(()) => Ok(()),
                        Err(err) => {
                            if err.to_string().contains("remained physically held") {
                                return Err(err);
                            }
                            warn!(
                                error = %err,
                                "direct uinput injection failed; falling back to clipboard paste"
                            );
                            self.inject_via_clipboard(&text[typed..], modifiers_held)
                        }
                    }
                } else {
                    self.inject_via_clipboard(text, modifiers_held)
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
        let mods = AtomicBool::new(false);
        assert!(injector
            .inject_text("", InjectionMode::SmartAuto, &mods)
            .is_ok());
        assert!(injector
            .inject_text("", InjectionMode::DirectUinput, &mods)
            .is_ok());
        assert!(injector
            .inject_text("", InjectionMode::ClipboardPaste, &mods)
            .is_ok());
    }

    #[test]
    fn stable_append_and_commit_remainder_are_strictly_left_to_right() {
        let mut typed: Vec<String> = Vec::new();
        let prev1: Vec<String> = vec!["hello".into()];
        let (out1, added1) = crate::injector::compute_stable_append(&typed, &prev1, "hello world");
        assert_eq!(out1, "hello");
        assert_eq!(added1, vec!["hello"]);
        typed.extend(added1);

        // Capitalization change at word 0 ("hello" -> "Hello") must NOT retype or flicker;
        // only newly confirmed word 1 ("world") is appended.
        let prev2: Vec<String> = vec!["hello".into(), "world".into()];
        let (out2, added2) =
            crate::injector::compute_stable_append(&typed, &prev2, "Hello world today");
        assert_eq!(out2, " world");
        assert_eq!(added2, vec!["world"]);
        typed.extend(added2);

        // Final commit appends only remaining word + punctuation + trailing space.
        let rem =
            crate::injector::compute_commit_remainder(&typed, "Hello world today.", true);
        assert_eq!(rem, " today. ");

        // If all words were already typed and only final period was added, append just ". ".
        let typed_all = vec!["hello".into(), "world".into()];
        let rem_punct =
            crate::injector::compute_commit_remainder(&typed_all, "Hello world.", true);
        assert_eq!(rem_punct, ". ");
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

    pub fn inject_text(
        &mut self,
        text: &str,
        mode: crate::types::InjectionMode,
        _modifiers_held: &std::sync::atomic::AtomicBool,
    ) -> anyhow::Result<()> {
        crate::windows_backend::inject_text(text, mode)
    }

    pub fn apply_live_diff(
        &mut self,
        backspaces: usize,
        suffix: &str,
        _modifiers_held: &std::sync::atomic::AtomicBool,
    ) -> anyhow::Result<()> {
        crate::windows_backend::apply_live_diff(backspaces, suffix)
    }
}
