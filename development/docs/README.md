# Vocalize Documentation

**Vocalize** is a local, on-device Rust desktop speech-to-text (STT) and system-wide voice-typing application for Linux, powered by [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR) via the vendored [`tinyasr`](https://github.com/dkaraush/tinyasr) Rust crate (`crates/tinyasr`, source-only without upstream model blobs).

## Key Capabilities

- **100% On-Device Inference**: Uses quantized INT4 Zipformer `.tzf` models (~28–38 MiB per pack) covering 75 languages across 38 language packs, paired with `silero_vad.onnx` and optional `tinylid.bin` / `tinypar.tpar`.
- **Native Desktop UI (`eframe` / `egui`)**:
  - **Playground**: Live voice-typing sandbox with record/stop, RMS audio level meter, model/language selector, streaming interim + committed transcript, and copy/clear actions.
  - **Models**: Browse all 38 TinyASR language packs plus VAD, LID, and TinyPar artifacts from Hugging Face, search/filter, download with progress bar and `.gz` decompression into `~/.local/share/vocalize/models/`, select active model, or delete.
  - **Settings**: Configure global shortcut (default `Ctrl + Alt + Space`), Toggle vs. Push-to-Talk mode, microphone source, injection strategy (`SmartAuto`, `ClipboardPaste`, `DirectUinput`), TinyLID auto-detect, CPU threads, beam width, and Linux capability diagnostics.
- **System-Wide Voice Typing**: Works across Linux Wayland and X11 applications—including Google Chrome—using `evdev` for global hotkeys and `uinput` + `wl-copy`/`xclip` (`xdotool` fallback) for text injection.

## Documentation Index

| Document | Description |
| --- | --- |
| [Architecture](architecture.md) | Crate layout, module responsibilities, audio/ASR/UI data flow, and configuration paths |
| [Models & TinyASR](models.md) | Hugging Face catalog, `.tzf.gz` / `.onnx.gz` / `.bin.gz` / `.tpar.gz` artifacts, download & decompression pipeline |
| [Shortcut & Injection](shortcut-and-injection.md) | `evdev` global hotkey listener, Toggle vs. Push-to-Talk, Smart Auto `uinput` + clipboard injection, and Linux permissions |
| [UI Design](ui-design.md) | `eframe`/`egui` layout, left sidebar navigation, Playground, Models, and Settings views |

## Quick Build & Run

```bash
# Build in release mode for optimal Zipformer inference speed
cargo build --release

# Run with info logging
RUST_LOG=info cargo run --release
```

> [!NOTE]
> For system-wide hotkeys and text injection without `sudo`, your user must have read access to `/dev/input/event*` (typically the `input` group) and write access to `/dev/uinput` (via a `udev` rule). See [Shortcut & Injection](shortcut-and-injection.md#linux-permissions) for setup details.
