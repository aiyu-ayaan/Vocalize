# Global Shortcut & Text Injection

Vocalize supports system-wide voice typing across Linux desktop environments (Wayland and X11), including Electron and Chromium-based browsers such as Google Chrome.

## Global Hotkey Listener (`src/hotkey.rs`)

- **Backend**: Linux `evdev` (`evdev = "0.13"`), reading keyboard event devices under `/dev/input/event*`.
- **Default Shortcut**: `Ctrl + Alt + Space` (`ShortcutConfig::default()` in `src/types.rs`), customizable with `ctrl`, `alt`, `shift`, `super_key`, and `key`.
- **Modes (`HotkeyMode`)**:
  - `Toggle` (default): Press the shortcut once to start `DictationTarget::SystemWide` listening; press again to stop and finalize.
  - `PushToTalk`: Hold the shortcut while speaking; releasing any key in the combo emits `HotkeyEvent::Released` and stops listening.

Because `evdev` operates at the kernel input-event layer, global shortcuts work identically on Wayland compositors (GNOME, KDE, Sway, Hyprland) and X11 without relying on compositor-specific global shortcut portals.

## Text Injection (`src/injector.rs`)

When `TranscriptEvent::Commit(text)` arrives while `DictationTarget::SystemWide` is active (with optional `trailing_space` appended from `AppConfig`), Vocalize injects the text using the configured `InjectionMode`:

| Mode | Behavior | Best For |
| --- | --- | --- |
| `SmartAuto` (default) | If text is pure printable ASCII, types directly via virtual `uinput` keyboard events; if text contains Unicode/non-ASCII characters, copies to clipboard (`wl-copy` on Wayland, `xclip` on X11) and sends `Ctrl+V` via `uinput` (with `xdotool` fallback on X11) | Mixed-language dictation across browsers, terminals, and editors |
| `ClipboardPaste` | Always writes text to clipboard (`wl-copy` / `xclip`) and triggers `Ctrl+V` via `uinput` (or `xdotool`) | Apps with strict key-repeat or layout issues |
| `DirectUinput` | Always emits virtual keystrokes through `/dev/uinput` (ASCII only) | Environments where clipboard preservation is critical |

## Linux Permissions & Diagnostics

`SystemDiagnostics` (`src/types.rs`) probes host capabilities and surfaces them in **Settings**:

- `evdev_accessible` / `evdev_detail`: Whether `/dev/input/event*` keyboard devices can be opened for reading.
- `uinput_accessible` / `uinput_detail`: Whether `/dev/uinput` can be opened for writing.
- `audio_backend`: Active capture command detected (`pw-record`, `parec`, or `arecord`).
- `clipboard_tool`: Active clipboard utility detected (`wl-copy`, `xclip`, or `xsel`).

### Linux Permissions Setup

If `evdev` or `uinput` reports permission denied:

```bash
# 1. Allow reading /dev/input/event* without root
sudo usermod -aG input "$USER"

# 2. Allow writing to /dev/uinput for virtual keyboard injection
echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' | sudo tee /etc/udev/rules.d/99-vocalize-uinput.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Log out and back in for the `input` group membership to take effect.
