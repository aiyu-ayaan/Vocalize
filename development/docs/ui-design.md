# Vocalize UI Design

Vocalize uses [`eframe`](https://crates.io/crates/eframe) / [`egui`](https://crates.io/crates/egui) (`0.31`) for a responsive, low-overhead native desktop interface, styled according to the `ui-ux-pro-max` Swiss Minimalism design system in `design-system/vocalize/MASTER.md` (Light & Dark themes, `#DC2626` recording primary, `#2563EB` action accent, 4/8px spacing rhythm, and custom `egui::Painter` vector icons).

## Layout & Navigation

The window is split into a persistent **left navigation sidebar** and a **main content pane** driven by `NavSection`:

1. **Playground** (`NavSection::Playground`, default)
2. **Models** (`NavSection::Models`)
3. **Settings** (`NavSection::Settings`)

A compact status footer in the sidebar displays the current `DictationState` (`Idle`, `LoadingModel`, `Listening`, `Finalizing`), the active `ShortcutConfig::display_label()` (e.g., `Ctrl + Alt + Space`), and the active model pack ID.

## Views

### 1. Playground (`src/ui/playground.rs`)

Interactive voice-typing sandbox (`DictationTarget::Playground`):
- **Transport Controls**: Start / Stop recording button and status badge.
- **Live Audio Meter**: Real-time RMS progress bar fed by `TranscriptEvent::AudioLevel(f32)`.
- **Model & Language Bar**: Quick selector for the active downloaded model pack and language code (or `"auto"` when TinyLID is enabled).
- **Transcript Area**:
  - Committed utterances rendered as editable/selectable text.
  - Live interim hypothesis rendered inline/below with distinct muted styling so users see streaming recognition immediately.
  - **Copy** and **Clear** buttons.

### 2. Models (`src/ui/models_view.rs`)

Model management view backed by `src/models.rs`:
- **Search & Filter**: Filter across all 38 TinyASR language packs and auxiliary models (`Vad`, `Lid`, `Paragraph`) by name, ID, or language code.
- **Model Cards / Rows**: Show pack name, supported languages, compressed size (`size_mb()`), and local status (Installed / Not Downloaded / Active).
- **Download Progress**: Per-model progress bar showing downloaded MiB / total MiB and `"Decompressing..."` state.
- **Actions**: `Download`, `Set Active`, and `Delete`.

### 3. Settings (`src/ui/settings_view.rs`)

System configuration and Linux diagnostics backed by `AppConfig` and `SystemDiagnostics`:
- **Global Shortcut**: Enable/disable toggle, modifier checkboxes (`Ctrl`, `Alt`, `Shift`, `Super`), trigger key selector, and `HotkeyMode` (`Toggle` vs. `PushToTalk`).
- **Audio Input**: Microphone source dropdown populated via `pactl` (with `"System Default"` option).
- **Text Injection**: `InjectionMode` selector (`SmartAuto`, `ClipboardPaste`, `DirectUinput`) and `trailing_space` toggle.
- **ASR Engine**: `auto_detect_language` (TinyLID) toggle, `threads` (`0` = auto), and `beam_width` (`1`–`8`).
- **Linux Diagnostics**: Live status indicators for `evdev`, `uinput`, audio backend (`pw-record` / `parec` / `arecord`), and clipboard tool (`wl-copy` / `xclip`).
