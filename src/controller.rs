use crate::asr::{DictationConfig, DictationHandle};
use crate::config::{AppConfig, AppPaths};
use crate::hotkey::HotkeyListener;
use crate::hud::PillHudProcess;
use crate::injector::{TextInjector, compute_commit_remainder, compute_stable_append};
use crate::models::ModelManager;
use crate::theme;
use crate::types::{
    DictationState, DictationTarget, HotkeyEvent, HotkeyMode, ModelEngine, ShortcutConfig,
    TranscriptEvent,
};
use crossbeam_channel::{Receiver, Sender, select};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

/// Commands sent from the UI (or CLI) to the background dictation supervisor.
#[derive(Debug)]
pub enum ControllerCommand {
    /// Start dictation targeting either the Playground or System-Wide active window.
    StartDictation(DictationTarget),
    /// Stop active dictation and finalize the open sentence.
    StopDictation,
    /// Push updated configuration to the background supervisor & hotkey listener.
    UpdateConfig(AppConfig),
    /// Temporarily pause or resume the global hotkey listener (e.g. during shortcut capture).
    SetHotkeyPaused(bool),
    /// Shut down the background supervisor cleanly.
    Shutdown,
}

/// Events forwarded from the background supervisor to the UI (if attached).
#[derive(Debug, Clone)]
pub enum ControllerEvent {
    Transcript(TranscriptEvent),
    TargetChanged(DictationTarget),
    HotkeyTriggered(HotkeyEvent),
    Notice { message: String, is_error: bool },
}

/// Always-on background dictation controller.
///
/// Runs in its own OS thread completely independent of the GUI event loop so that
/// pressing the global shortcut (`Ctrl + Alt + Space`) works reliably even when
/// Google Chrome or another app is maximized, or when the Vocalize window is
/// minimized / hidden on Wayland (where compositors throttle occluded windows).
pub struct BackgroundController {
    cmd_tx: Sender<ControllerCommand>,
    pub event_rx: Receiver<ControllerEvent>,
    pub hotkey_warning: Option<String>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl BackgroundController {
    pub fn start(paths: AppPaths, initial_config: AppConfig) -> Self {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let (hotkey_tx, hotkey_rx) = crossbeam_channel::unbounded();

        let hotkey_shortcut = Arc::new(Mutex::new(initial_config.shortcut.clone()));
        let hotkey_enabled = Arc::new(AtomicBool::new(initial_config.global_shortcut_enabled));
        let modifiers_held = Arc::new(AtomicBool::new(false));

        let (hotkey_listener, hotkey_warning) = match HotkeyListener::start(
            Arc::clone(&hotkey_shortcut),
            Arc::clone(&hotkey_enabled),
            Arc::clone(&modifiers_held),
            hotkey_tx,
        ) {
            Ok(listener) => {
                info!(
                    "Background global hotkey active: {}",
                    initial_config.shortcut.display_label()
                );
                (Some(listener), None)
            }
            Err(err) => {
                warn!("Global hotkey listener unavailable: {err:#}");
                (None, Some(err.to_string()))
            }
        };

        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_worker = Arc::clone(&shutdown);
        let models_dir = paths.models_dir.clone();

        let worker = thread::Builder::new()
            .name("vocalize-controller".to_string())
            .spawn(move || {
                supervisor_loop(
                    models_dir,
                    initial_config,
                    hotkey_shortcut,
                    hotkey_enabled,
                    modifiers_held,
                    hotkey_listener,
                    hotkey_rx,
                    cmd_rx,
                    event_tx,
                    shutdown_worker,
                );
            })
            .expect("failed to spawn vocalize-controller thread");

        Self {
            cmd_tx,
            event_rx,
            hotkey_warning,
            shutdown,
            worker: Some(worker),
        }
    }

    pub fn start_dictation(&self, target: DictationTarget) {
        let _ = self.cmd_tx.send(ControllerCommand::StartDictation(target));
    }

    pub fn stop_dictation(&self) {
        let _ = self.cmd_tx.send(ControllerCommand::StopDictation);
    }

    pub fn update_config(&self, config: AppConfig) {
        let _ = self.cmd_tx.send(ControllerCommand::UpdateConfig(config));
    }

    pub fn set_hotkey_paused(&self, paused: bool) {
        let _ = self.cmd_tx.send(ControllerCommand::SetHotkeyPaused(paused));
    }

    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = self.cmd_tx.send(ControllerCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for BackgroundController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Waits briefly for physically held modifier keys (Ctrl/Alt/Shift/Super) to be released
/// before injecting keystrokes, preventing accidental OS shortcuts like Ctrl+Alt+L (screen lock).
fn wait_for_modifiers_released(modifiers_held: &AtomicBool, timeout: Duration) {
    let start = Instant::now();
    let mut waited = false;
    while modifiers_held.load(Ordering::Relaxed) && start.elapsed() < timeout {
        waited = true;
        thread::sleep(Duration::from_millis(10));
    }
    if waited {
        // Brief settle delay so the display server processes the physical modifier release.
        thread::sleep(Duration::from_millis(25));
    }
}

#[allow(clippy::too_many_arguments)]
fn supervisor_loop(
    models_dir: std::path::PathBuf,
    mut config: AppConfig,
    hotkey_shortcut: Arc<Mutex<ShortcutConfig>>,
    hotkey_enabled: Arc<AtomicBool>,
    modifiers_held: Arc<AtomicBool>,
    _hotkey_listener: Option<HotkeyListener>,
    hotkey_rx: Receiver<HotkeyEvent>,
    cmd_rx: Receiver<ControllerCommand>,
    event_tx: Sender<ControllerEvent>,
    shutdown: Arc<AtomicBool>,
) {
    let model_manager = ModelManager::new(models_dir);
    let mut injector = TextInjector::new();
    let mut hud = PillHudProcess::new();
    let (transcript_tx, transcript_rx) = crossbeam_channel::unbounded::<TranscriptEvent>();

    let mut dictation_state = DictationState::Idle;
    let mut active_target = DictationTarget::Playground;
    let mut active_engine = ModelEngine::TinyAsr;
    let mut dictation_handle: Option<DictationHandle> = None;
    let mut hotkey_paused = false;
    let mut pending_injections: VecDeque<String> = VecDeque::new();
    let mut session_committed = String::new();
    let mut live_typed_words: Vec<String> = Vec::new();
    let mut prev_interim_words: Vec<String> = Vec::new();

    let start_session = |target: DictationTarget,
                         config: &AppConfig,
                         model_manager: &ModelManager,
                         dictation_state: &mut DictationState,
                         active_target: &mut DictationTarget,
                         active_engine: &mut ModelEngine,
                         dictation_handle: &mut Option<DictationHandle>,
                         transcript_tx: &Sender<TranscriptEvent>,
                         event_tx: &Sender<ControllerEvent>| {
        if *dictation_state != DictationState::Idle {
            return;
        }
        let Some(model_info) = ModelManager::find_by_id(&config.active_model_id) else {
            let _ = event_tx.send(ControllerEvent::Notice {
                message: format!("Unknown model '{}'", config.active_model_id),
                is_error: true,
            });
            return;
        };
        if !model_manager.is_installed(&model_info) {
            let _ = event_tx.send(ControllerEvent::Notice {
                message: format!(
                    "Model '{}' is not installed. Download it in Models.",
                    model_info.id
                ),
                is_error: true,
            });
            return;
        }
        if model_info.engine == ModelEngine::TinyAsr && !model_manager.is_vad_installed() {
            let _ = event_tx.send(ControllerEvent::Notice {
                message: "Silero VAD is not installed. Download it in Models.".to_string(),
                is_error: true,
            });
            return;
        }

        let lid_path = if model_info.engine == ModelEngine::TinyAsr
            && config.auto_detect_language
            && model_manager.lid_path().exists()
        {
            Some(model_manager.lid_path())
        } else {
            None
        };

        let ptt_mod = config.hotkey_mode == HotkeyMode::PushToTalk
            && (config.shortcut.ctrl || config.shortcut.alt || config.shortcut.super_key);
        let live_streaming = config.live_typing && target == DictationTarget::SystemWide && !ptt_mod;

        let cfg = DictationConfig {
            engine: model_info.engine,
            asr_path: model_manager.model_path(&model_info),
            vad_path: model_manager.vad_path(),
            lid_path,
            language: config.language.clone(),
            auto_detect: config.auto_detect_language,
            threads: config.threads,
            beam_width: config.beam_width,
            input_device: config.input_device.clone(),
            live_streaming,
        };

        *active_target = target;
        *active_engine = model_info.engine;
        let _ = event_tx.send(ControllerEvent::TargetChanged(target));

        match DictationHandle::start(cfg, transcript_tx.clone()) {
            Ok(handle) => {
                *dictation_handle = Some(handle);
                *dictation_state = DictationState::LoadingModel;
                let _ = event_tx.send(ControllerEvent::Transcript(TranscriptEvent::StateChanged(
                    DictationState::LoadingModel,
                )));
                info!("Dictation started (target={target:?})");
            }
            Err(err) => {
                error!("Failed to start dictation: {err:#}");
                *dictation_state = DictationState::Idle;
                let _ = event_tx.send(ControllerEvent::Notice {
                    message: format!("Failed to start dictation: {err}"),
                    is_error: true,
                });
            }
        }
    };

    let stop_session = |dictation_state: &mut DictationState,
                        dictation_handle: &mut Option<DictationHandle>,
                        event_tx: &Sender<ControllerEvent>| {
        if let Some(handle) = dictation_handle.as_ref() {
            handle.stop();
            *dictation_state = DictationState::Finalizing;
            let _ = event_tx.send(ControllerEvent::Transcript(TranscriptEvent::StateChanged(
                DictationState::Finalizing,
            )));
            info!("Dictation stop requested");
        }
    };

    while !shutdown.load(Ordering::Relaxed) {
        select! {
            recv(cmd_rx) -> msg => {
                match msg {
                    Ok(ControllerCommand::StartDictation(target)) => {
                        start_session(
                            target,
                            &config,
                            &model_manager,
                            &mut dictation_state,
                            &mut active_target,
                            &mut active_engine,
                            &mut dictation_handle,
                            &transcript_tx,
                            &event_tx,
                        );
                    }
                    Ok(ControllerCommand::StopDictation) => {
                        stop_session(&mut dictation_state, &mut dictation_handle, &event_tx);
                    }
                    Ok(ControllerCommand::UpdateConfig(new_cfg)) => {
                        if let Ok(mut guard) = hotkey_shortcut.lock() {
                            *guard = new_cfg.shortcut.clone();
                        }
                        hotkey_enabled.store(
                            new_cfg.global_shortcut_enabled && !hotkey_paused,
                            Ordering::Relaxed,
                        );
                        config = new_cfg;
                        let ptt_mod = config.hotkey_mode == HotkeyMode::PushToTalk
                            && (config.shortcut.ctrl
                                || config.shortcut.alt
                                || config.shortcut.super_key);
                        if config.live_typing && !ptt_mod {
                            let dark = theme::resolve_dark_mode(config.theme, None);
                            hud.set_state(DictationState::Idle, dark);
                        }
                    }
                    Ok(ControllerCommand::SetHotkeyPaused(paused)) => {
                        hotkey_paused = paused;
                        hotkey_enabled.store(
                            config.global_shortcut_enabled && !hotkey_paused,
                            Ordering::Relaxed,
                        );
                    }
                    Ok(ControllerCommand::Shutdown) | Err(_) => {
                        break;
                    }
                }
            }
            recv(hotkey_rx) -> msg => {
                if let Ok(ev) = msg {
                    if !config.global_shortcut_enabled || hotkey_paused {
                        continue;
                    }
                    let _ = event_tx.send(ControllerEvent::HotkeyTriggered(ev));
                    match (config.hotkey_mode, ev) {
                        (HotkeyMode::Toggle, HotkeyEvent::Pressed) => {
                            if dictation_state == DictationState::Idle {
                                start_session(
                                    DictationTarget::SystemWide,
                                    &config,
                                    &model_manager,
                                    &mut dictation_state,
                                    &mut active_target,
                                    &mut active_engine,
                                    &mut dictation_handle,
                                    &transcript_tx,
                                    &event_tx,
                                );
                            } else if dictation_state == DictationState::Listening
                                || dictation_state == DictationState::LoadingModel
                            {
                                stop_session(&mut dictation_state, &mut dictation_handle, &event_tx);
                            }
                        }
                        (HotkeyMode::Toggle, HotkeyEvent::Released) => {}
                        (HotkeyMode::PushToTalk, HotkeyEvent::Pressed) => {
                            if dictation_state == DictationState::Idle {
                                start_session(
                                    DictationTarget::SystemWide,
                                    &config,
                                    &model_manager,
                                    &mut dictation_state,
                                    &mut active_target,
                                    &mut active_engine,
                                    &mut dictation_handle,
                                    &transcript_tx,
                                    &event_tx,
                                );
                            }
                        }
                        (HotkeyMode::PushToTalk, HotkeyEvent::Released) => {
                            if dictation_state == DictationState::Listening
                                || dictation_state == DictationState::LoadingModel
                            {
                                stop_session(&mut dictation_state, &mut dictation_handle, &event_tx);
                            }
                        }
                    }
                }
            }
            recv(transcript_rx) -> msg => {
                if let Ok(ev) = msg {
                    let _ = active_engine;
                    let live_typing_active = config.live_typing
                        && !(config.hotkey_mode == HotkeyMode::PushToTalk
                            && (config.shortcut.ctrl
                                || config.shortcut.alt
                                || config.shortcut.super_key));
                    let show_hud = !live_typing_active;

                    match &ev {
                        TranscriptEvent::StateChanged(state) => {
                            dictation_state = *state;
                            if *state == DictationState::LoadingModel {
                                session_committed.clear();
                                live_typed_words.clear();
                                prev_interim_words.clear();
                            } else if *state == DictationState::Idle {
                                dictation_handle = None;
                                session_committed.clear();
                                live_typed_words.clear();
                                prev_interim_words.clear();
                            }
                            let dark = theme::resolve_dark_mode(config.theme, None);
                            if show_hud || *state == DictationState::Idle {
                                hud.set_state(*state, dark);
                            }
                        }
                        TranscriptEvent::Interim(text) => {
                            let interim = text.trim();
                            let combined = if session_committed.is_empty() {
                                interim.to_string()
                            } else if interim.is_empty() {
                                session_committed.clone()
                            } else {
                                format!("{session_committed} {interim}")
                            };
                            if show_hud && !combined.is_empty() {
                                let wc = combined.split_whitespace().count();
                                hud.set_text(&combined, wc);
                            }

                            // Strictly left-to-right append-only Live Typing (zero backspaces /
                            // zero flickering) when enabled and no OS modifiers are held.
                            if config.live_typing
                                && active_target == DictationTarget::SystemWide
                                && !interim.is_empty()
                                && interim.is_ascii()
                                && !modifiers_held.load(Ordering::Relaxed)
                                && pending_injections.is_empty()
                            {
                                // ONNX engines produce high-accuracy full-context interims, so
                                // treat all completed words before the trailing word as confirmed
                                // immediately instead of waiting for a second interim pass.
                                let cur_words: Vec<String> =
                                    interim.split_whitespace().map(str::to_string).collect();
                                let confirm_ref: &[String] =
                                    if active_engine == ModelEngine::TinyAsr {
                                        &prev_interim_words
                                    } else {
                                        &cur_words
                                    };
                                let (append_text, added_words) = compute_stable_append(
                                    &live_typed_words,
                                    confirm_ref,
                                    interim,
                                );
                                if !append_text.is_empty()
                                    && injector
                                        .inject_text(
                                            &append_text,
                                            config.injection_mode,
                                            &modifiers_held,
                                        )
                                        .is_ok()
                                {
                                    live_typed_words.extend(added_words);
                                }
                                prev_interim_words = cur_words;
                            }
                        }
                        TranscriptEvent::AudioLevel(level) => {
                            if show_hud {
                                hud.set_level(*level);
                            }
                        }
                        TranscriptEvent::Commit(text) => {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                if !session_committed.is_empty() {
                                    session_committed.push(' ');
                                }
                                session_committed.push_str(trimmed);
                                if show_hud {
                                    let wc = session_committed.split_whitespace().count();
                                    hud.set_text(&session_committed, wc);
                                }
                            }
                            if !trimmed.is_empty() && active_target == DictationTarget::SystemWide {
                                let remainder = compute_commit_remainder(
                                    &live_typed_words,
                                    trimmed,
                                    config.trailing_space,
                                );
                                live_typed_words.clear();
                                prev_interim_words.clear();
                                if !remainder.is_empty() {
                                    pending_injections.push_back(remainder);
                                }
                            } else {
                                live_typed_words.clear();
                                prev_interim_words.clear();
                            }
                        }
                        _ => {}
                    }
                    let _ = event_tx.send(ControllerEvent::Transcript(ev));
                }
            }
            default(Duration::from_millis(20)) => {}
        }

        // Flush all queued system-wide text as one combined payload once Ctrl/Alt/Super are released.
        if !pending_injections.is_empty() && !modifiers_held.load(Ordering::Relaxed) {
            wait_for_modifiers_released(&modifiers_held, Duration::from_millis(200));
            if !modifiers_held.load(Ordering::Relaxed) {
                let mut combined = String::new();
                while let Some(part) = pending_injections.pop_front() {
                    combined.push_str(&part);
                }
                if !combined.is_empty() {
                    if let Err(err) =
                        injector.inject_text(&combined, config.injection_mode, &modifiers_held)
                    {
                        warn!("System-wide text injection failed: {err:#}");
                        let _ = event_tx.send(ControllerEvent::Notice {
                            message: format!("Text injection failed: {err}"),
                            is_error: true,
                        });
                    }
                }
            }
        }
    }

    if let Some(handle) = dictation_handle.take() {
        handle.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_for_modifiers_released_returns_immediately_when_clear() {
        let held = AtomicBool::new(false);
        let start = Instant::now();
        wait_for_modifiers_released(&held, Duration::from_millis(200));
        assert!(start.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn wait_for_modifiers_released_waits_until_cleared() {
        let held = Arc::new(AtomicBool::new(true));
        let held_bg = Arc::clone(&held);
        let t = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            held_bg.store(false, Ordering::Relaxed);
        });
        let start = Instant::now();
        wait_for_modifiers_released(&held, Duration::from_millis(300));
        let elapsed = start.elapsed();
        t.join().unwrap();
        assert!(elapsed >= Duration::from_millis(30));
        assert!(elapsed < Duration::from_millis(250));
    }
}
