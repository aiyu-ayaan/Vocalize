<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/icons/vocalize-horizontal-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/icons/vocalize-horizontal.svg" />
    <img src="assets/icons/vocalize-horizontal.svg" alt="Vocalize" width="320" />
  </picture>
</p>

# Vocalize

[![Release](https://img.shields.io/github/v/release/aiyu-ayaan/Vocalize?include_prereleases&label=release)](https://github.com/aiyu-ayaan/Vocalize/releases)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Last commit](https://img.shields.io/github/last-commit/aiyu-ayaan/Vocalize/master)](https://github.com/aiyu-ayaan/Vocalize/commits/master)
![Rust](https://img.shields.io/badge/language-Rust%202024-000000?logo=rust&logoColor=white)
![egui](https://img.shields.io/badge/UI-eframe%20%2F%20egui%200.31-2563EB)
![TinyASR](https://img.shields.io/badge/STT-TelegramMessenger%2FTinyASR-DC2626)
![Platforms](https://img.shields.io/badge/platforms-Linux%20(Wayland%20%2F%20X11)%20%7C%20Windows-informational)
![Languages](https://img.shields.io/badge/languages-75%20(38%20packs)-success)

A local, on-device voice typing desktop application written in Rust, powered by [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR) (`tinyasr` quantized INT4 Zipformer + Silero VAD + optional TinyLID). Zero cloud dependency, zero API keys, and system-wide dictation directly into browsers, editors, and terminals.

<p align="center">
  <img src="assets/vocalize-launch.gif" alt="Vocalize launch film: offline voice typing across any app" width="288" />
</p>

- **100% On-Device Multi-Engine Speech-to-Text**:
  - **TinyASR** (Apache-2.0): Quantized INT4 Zipformer (~28–38 MiB per pack) across **75 languages** (38 downloadable packs) with live streaming + optional **TinyLID**
  - **NVIDIA Parakeet V3 INT8** (CC-BY-4.0, via `transcribe-rs` ONNX): ~671 MiB, 25 European languages with automatic language detection
  - **Moonshine Base** (MIT, via `transcribe-rs` ONNX): ~245 MiB, fast English dictation
  - **SenseVoice INT8** (Apache-2.0, via `transcribe-rs` ONNX): ~230 MiB, multilingual EN/ZH/JA/KO/YUE
- **System-Wide Voice Typing**: Dictate into any focused window (Google Chrome, VS Code, GNOME Terminal, CLIs, editors) across Wayland, X11, and Windows
- **Global Hotkeys (`evdev` / Win32)**: Configurable shortcut (default `Ctrl + Alt + Space`) with **Toggle** and **Push-to-Talk** modes, plus an interactive **Map Shortcut** modal pop-up to record key combinations live
- **Modifier-Safe Text Injection**: Queries the Linux kernel (`EVIOCGKEY`) before every virtual keystroke so physically held `Ctrl`/`Alt`/`Super` keys never combine with injected text to trigger OS shortcuts
- **Live Typing (Left-to-Right Streaming)**: Optional append-only cursor streaming that types stabilized words left-to-right with zero backspacing or flickering (in Toggle mode or with modifier-free shortcuts like `Pause` / `F9`)
- **Zero-Focus-Steal Pill HUD**: Always-on-top bottom-center overlay (`GTK3 WindowType.POPUP` override-redirect on Linux) that follows the focused monitor across multi-display setups, showing pulsing state, live waveform, word count, and streaming text without stealing focus
- **Dictate, Models & Settings UI**: Native `eframe`/`egui` desktop UI with custom title bar, sidebar navigation, Light/Dark system theme, one-click Hugging Face model downloads, `cosmic-text` multi-script shaping (Latin, Devanagari, Arabic/Urdu/Persian, Thai, CJK), and headless `--background` daemon mode

UI design tokens: [`design-system/vocalize/MASTER.md`](design-system/vocalize/MASTER.md).

---

## Screenshots

| Dictate | Models |
| :---: | :---: |
| ![Dictate](assets/screenshots/dictate.png) | ![Models](assets/screenshots/models.png) |

| Settings |
| :---: |
| ![Settings](assets/screenshots/settings.png) |

---

## How It Fits Together

```mermaid
flowchart LR
    Mic["Microphone\n(pw-record / parec / arecord / Win32 WaveIn)"] -->|16 kHz f32le 40 ms frames| ASR["ASR Worker\n(TinyASR + Silero VAD + TinyLID)"]
    Keys["Global Hotkey Listener\n(Linux evdev / Win32)"] -->|Pressed / Released + modifiers_held| Ctrl["BackgroundController\n(Independent OS Thread)"]
    ASR -->|Interim / Commit / AudioLevel| Ctrl
    Ctrl -->|SmartAuto uinput / Clipboard / Win32 SendInput| Dest["Focused App\n(Chrome, Terminal, Editor)"]
    Ctrl -->|JSON lines via stdin| HUD["Floating Pill HUD\n(GTK3 POPUP override-redirect)"]
    Ctrl <-->|crossbeam channels| UI["Native Desktop UI\n(eframe / egui 0.31)"]
```

### Source Layout

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | App entrypoint, tracing setup, `--background` headless daemon mode |
| `src/controller.rs` | Always-on background supervisor thread owning hotkey, ASR, injection queue, and HUD |
| `src/asr.rs` | TinyASR streaming inference, Silero VAD, TinyLID auto-detection, 180 ms stop tail drain |
| `src/audio.rs` | 16 kHz mono audio capture (`pw-record` / `parec` / `arecord`) and `pactl` device enumeration |
| `src/hotkey.rs` | Linux `evdev` multi-keyboard global shortcut listener and modifier state machine |
| `src/injector.rs` | `SmartAuto` (`uinput` + `wl-copy`/`xclip` fallback), kernel `EVIOCGKEY` modifier guard, left-to-right live append helpers |
| `src/hud.rs` | Non-focus-stealing bottom-center pill HUD with AT-SPI2 / X11 multi-monitor focus tracking |
| `src/models.rs` | Full 38-pack TinyASR catalog + Silero VAD / TinyLID / TinyPar async downloader & gzip decompressor |
| `src/config.rs` | Atomic XDG JSON configuration (`~/.config/vocalize/config.json`) |
| `src/ui/` | `eframe`/`egui` desktop UI (`kit.rs`, `transcript.rs` with `cosmic-text` shaping, `playground.rs` Dictate view, `models_view.rs`, `settings_view.rs`) |
| `src/windows_backend.rs` | Windows Win32 WaveIn audio, `GetAsyncKeyState` hotkey listener, and `SendInput` Unicode injector |
| `crates/tinyasr/` | Vendored source-only `tinyasr` Rust crate (Apache-2.0) |

---

## Performance & Resource Usage

Measured live on **Intel Core i5-10200H** (4 cores / 8 threads @ 2.40 GHz), Linux Wayland, `en-es-it-pt.tzf` (36 MiB INT4 Zipformer), `threads = Auto (4)`, `beam_width = 4`:

| State | CPU Usage (1-core equiv.) | % of Total 8-Thread CPU | Memory (`VmRSS`) |
| --- | --- | --- | --- |
| **Active Live Dictation** | ~154% (`vocalize-asr` 47% + 3 `tinyasr` workers ~34% each + UI 5%) | ~19.3% | ~320 MiB |
| **Global Hotkey Thread (`evdev`)** | ~0.7% | <0.1% | — |
| **Idle (UI Open / Ready)** | ~1.3% | ~0.17% | ~320–330 MiB |

Tip: Set **Beam Width = 1 (Fast Greedy)** or lower **CPU Threads** in **Settings -> Audio & Engine** to reduce active CPU draw further on battery.

---

## Getting Started

### Download (Prebuilt Binaries)

Prebuilt **Linux x86_64** (`.AppImage` and `.tar.gz`) and **Windows x86_64** (`.zip`) binaries are published on [GitHub Releases](https://github.com/aiyu-ayaan/Vocalize/releases).

- **Linux x86_64 (AppImage installer, no root required)** — installs the AppImage, application menu entry, icon, and `vocalize` CLI into `~/.local`:

  ```bash
  curl -fsSL https://raw.githubusercontent.com/aiyu-ayaan/Vocalize/master/scripts/install-linux.sh | sh -s -- --channel alpha
  # Uninstall:
  # curl -fsSL https://raw.githubusercontent.com/aiyu-ayaan/Vocalize/master/scripts/install-linux.sh | sh -s -- --uninstall
  ```

  Or download `Vocalize-<version>.AppImage` / `vocalize-v<version>-linux-x86_64.tar.gz` directly from [GitHub Releases](https://github.com/aiyu-ayaan/Vocalize/releases).

- **Windows x86_64** — download `vocalize-v<version>-windows-x86_64.zip` from [GitHub Releases](https://github.com/aiyu-ayaan/Vocalize/releases), extract it, and run `vocalize.exe`.

### Prerequisites (Linux)

- Rust toolchain (`cargo`, Rust 2024 edition)
- Audio capture: `pipewire` (`pw-record`), `pulseaudio-utils` (`parec`), or `alsa-utils` (`arecord`)
- Clipboard (optional, for Unicode / Clipboard Paste mode): `wl-clipboard` (`wl-copy`) on Wayland or `xclip` on X11
- Floating Pill HUD (optional): `python3` with `python3-gi`, `gir1.2-gtk-3.0`, and `gir1.2-atspi-2.0`

### Linux Input Permissions (`evdev` + `uinput`)

Global shortcuts and direct `uinput` typing require access to `/dev/input/event*` and `/dev/uinput`:

```bash
# 1. Read physical keyboards for global shortcuts
sudo usermod -aG input "$USER"

# 2. Write virtual keystrokes via /dev/uinput
echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' | sudo tee /etc/udev/rules.d/99-vocalize-uinput.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Log out and back in for the `input` group change to take effect. You can verify all permissions in **Settings -> System Diagnostics**.

### Build & Run from Source

```bash
# Build and run optimized release binary (recommended for fast TinyASR inference)
./run.sh

# Run in headless background daemon mode (global shortcut + pill HUD, no main window)
./run.sh --background

# Enable automatic startup on login (Linux XDG autostart)
./install-autostart.sh              # headless background mode (default)
./install-autostart.sh --gui        # open main window on login
./install-autostart.sh --uninstall  # remove from startup

# Run debug build with verbose logs
./run.sh --debug

# Run unit tests
cargo test --locked
```

On first launch, open **Models** to download your preferred language pack and `silero_vad.onnx`.

---

## License

- **Vocalize**: [Apache License 2.0](LICENSE)
- **TinyASR (`crates/tinyasr` & model weights)**: [Apache License 2.0](crates/tinyasr/LICENSE) (`TelegramMessenger/TinyASR`)
- **NVIDIA Parakeet V3 (`parakeet-tdt-0.6b-v3` ONNX)**: CC-BY-4.0 (Attribution: NVIDIA NeMo / `istupakov/onnx-asr`)
- **Moonshine Base (ONNX)**: MIT License (UsefulSensors)
- **SenseVoice (ONNX)**: Apache License 2.0 (FunASR / sherpa-onnx)
- **Silero VAD (`silero_vad.onnx`)**: MIT License
