# Vocalize Architecture

Vocalize is structured as a single-binary native Rust desktop application (`vocalize` v0.1.0, Rust 2024 edition) combining an `eframe`/`egui` UI thread with background worker threads for audio capture, TinyASR inference, model downloads, and `evdev` global hotkey listening.

## High-Level Data Flow

```mermaid
flowchart LR
    Mic["Mic Source (pw-record / parec / arecord)"] -->|"16 kHz mono f32 PCM"| Audio["audio.rs"]
    Audio -->|"PCM chunks + RMS level"| ASR["asr.rs (tinyasr + Silero VAD + TinyLID)"]
    Hotkey["hotkey.rs (evdev Ctrl+Alt+Space)"] -->|"HotkeyEvent::Pressed / Released"| App["ui/mod.rs (App Coordinator)"]
    ASR -->|"TranscriptEvent (Interim / Commit / AudioLevel)"| App
    App -->|"DictationTarget::Playground"| Playground["ui/playground.rs"]
    App -->|"DictationTarget::SystemWide"| Injector["injector.rs (uinput / wl-copy / xclip / xdotool)"]
```

## Module Map

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Binary entry point; initializes `tracing_subscriber` and launches the `eframe` desktop window |
| `src/lib.rs` | Library root exporting shared modules for binary and integration tests |
| `src/types.rs` | Core domain types: `NavSection`, `HotkeyMode`, `InjectionMode`, `ShortcutConfig`, `ModelKind`, `ModelInfo`, `DownloadEvent`, `DictationState`, `DictationTarget`, `TranscriptEvent`, `HotkeyEvent`, `SystemDiagnostics` |
| `src/config.rs` | `AppConfig` JSON persistence (`serde`), `AppPaths` XDG resolution (`io.vocalize.Vocalize`), atomic temp-file + rename writes |
| `src/models.rs` | Static catalog of 38 TinyASR packs + VAD/LID/TinyPar, Hugging Face HTTPS download via `reqwest`, streaming `flate2` gzip decompression, local model inventory & deletion |
| `src/audio.rs` | Linux audio capture spawning `pw-record` (PipeWire) with `parec` (PulseAudio) and `arecord` (ALSA) fallbacks at 16 kHz mono `f32le`, `pactl` source enumeration, and RMS level calculation |
| `src/asr.rs` | Wraps `tinyasr` Zipformer streaming recognizer, `silero_vad.onnx` voice activity detection, optional `tinylid.bin` language ID, and optional `tinypar.tpar` punctuation/paragraphing; emits `TranscriptEvent` |
| `src/hotkey.rs` | Scans `/dev/input/event*` keyboards via `evdev`, tracks modifier + trigger key state, and emits `HotkeyEvent::Pressed` / `HotkeyEvent::Released` |
| `src/injector.rs` | Injects committed text into external focused windows using `SmartAuto`, `ClipboardPaste`, or `DirectUinput`, plus Linux diagnostic probing (`SystemDiagnostics`) |
| `src/ui/mod.rs` | `eframe::App` state, left sidebar (`NavSection`: Playground, Models, Settings), channel polling, and routing between `DictationTarget::Playground` and `DictationTarget::SystemWide` |
| `src/ui/playground.rs` | Live dictation sandbox: record/stop toggle, RMS meter, active model/language display, interim + committed transcript view, copy/clear |
| `src/ui/models_view.rs` | Model browser with search/filter, download progress bars, active model selection, and delete controls |
| `src/ui/settings_view.rs` | Shortcut editor, `HotkeyMode`, mic selector, `InjectionMode`, TinyLID toggle, threads, beam width, and Linux `SystemDiagnostics` panel |

## Configuration & Storage Paths

Vocalize uses `directories::ProjectDirs::from("io", "vocalize", "Vocalize")` for standard XDG paths:

- **Config file**: `~/.config/vocalize/config.json` (`AppConfig`)
- **Models directory**: `~/.local/share/vocalize/models/` (decompressed `.tzf`, `.onnx`, `.bin`, `.tpar` files)

`AppConfig::save_to` writes to `config.json.tmp` and atomically renames to `config.json` to prevent partial writes on crash.

## Concurrency Model

- **UI Thread (`eframe`/`egui`)**: Never blocks on network, disk decompression, or model inference. Communicates with workers over `crossbeam-channel` (`TranscriptEvent`, `DownloadEvent`, `HotkeyEvent`).
- **Audio + ASR Worker**: Captures 16 kHz mono `f32` frames, computes RMS for `TranscriptEvent::AudioLevel`, feeds frames to TinyASR, and emits `Interim` / `Commit` events.
- **Hotkey Thread**: Polls `evdev` input devices and sends `HotkeyEvent` to the coordinator.
- **Download Thread**: Streams `.gz` artifacts from Hugging Face, reports byte progress, decompresses to `~/.local/share/vocalize/models/`, and emits `DownloadEvent::Completed`.
