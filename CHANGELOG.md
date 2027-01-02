## v0.0.2 (2027-01-02)

- !fix: dead shortcut, repeated words in live typing and silent microphone failures

## v0.0.1-alpha.2 (2026-12-31)

- fix: one shortcut listener across copies, faster startup, lower idle CPU
- docs: update README with release badge, download links, and build instructions
- !patch(windows): copy packed WAVEINCAPSW.szPname before slicing
- !patch(windows): fix MMSYSERR_NOERROR import path for Windows build
- !patch(windows): fix ort-sys Windows build and gate release on Windows

## v0.0.1-alpha.1 (2026-12-31)

- !alpha: track Cargo.lock for reproducible alpha release
- docs: add 2K launch video and README GIF
- !alpha: add Kinetic Wave logo kit, Linux AppImage packaging, and installer
- Refactor code structure for improved readability and maintainability
- !alpha: add release workflow, UI screenshots, and README updates
- feat(ui): redesign with sidebar and custom title bar, shape text in every script
- feat(ui): rebuild Settings and shortcut dialog, stop the pill HUD from lagging
- feat(ui): rebuild Models as a plain list, installed first, in everyday words
- feat(ui): replace sidebar with a custom title bar and rebuild Dictate as a ruled page
- feat(ui): add steno-paper design kit with bundled fonts and AA-checked palette
- fix(onnx): remove high RMS gate blocking ONNX live streaming and emit completed words on first interim
- feat(asr): add pause-chunked live streaming for ONNX models and Native vs Chunked Streaming badges
- fix(onnx): cache loaded ONNX models, start mic immediately, keep pill HUD active for batch models, quiet ort logs
- feat(ui): display ONNX engine badges, skip VAD for ONNX models, and document engines in README
- feat(asr): add Parakeet V3, Moonshine Base, and SenseVoice ONNX engines via transcribe-rs
- feat(ops): add XDG autostart installer script and document startup setup
- chore: add Apache-2.0 LICENSE
- docs: add Domus-style README with architecture diagram, CPU benchmarks, setup, and licensing
- perf(injector): smooth uinput keystroke pacing to 2ms for live typing
- feat(live-typing): make streaming append-only left-to-right, hide pill when active, add AT-SPI2 monitor tracking
- fix(controller): preserve live-typed diff when finalizing under held modifiers
- feat(ui): add Map Shortcut modal, Live Typing option, and clean Playground transcript
- feat(hud): add zero-focus-steal multi-monitor pill HUD and live typing controller
- feat(input): add kernel-verified modifier-safe injection, tail drain, and live diff
- feat(background): move global shortcut to independent thread, fix cursor end-tracking, add Auto/Dark/Light theme
- feat(platform): add Windows Win32 backend and multi-DE Linux auto theme detection
- Add .gitattributes to mark agent and claude directories as vendored
- chore: add run.sh launcher supporting release and debug modes
- docs: sync development/docs with vendored tinyasr and ui-ux-pro-max design system
- feat(ui): add egui Playground, Models, and Settings UI with ui-ux-pro-max design system
- feat(input): add evdev global shortcut listener and uinput/clipboard text injector
- feat(core): add TinyASR model catalog, HF downloader, PipeWire audio, and streaming ASR
- design: add Vocalize ui-ux-pro-max MASTER design system
- docs: add Vocalize architecture, models, shortcut, and UI docs
- feat: scaffold Vocalize Rust app with vendored tinyasr and config

