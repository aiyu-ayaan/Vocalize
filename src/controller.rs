use crate::asr::{DictationConfig, DictationHandle};
use crate::config::{AppConfig, AppPaths};
use crate::hotkey::HotkeyListener;
use crate::injector::TextInjector;
use crate::models::ModelManager;
use crate::types::{
    DictationState, DictationTarget, HotkeyEvent, HotkeyMode, ShortcutConfig, TranscriptEvent,
};
use crossbeam_channel::{Receiver, Sender, select};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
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

        let (hotkey_listener, hotkey_warning) = match HotkeyListener::start(
            Arc::clone(&hotkey_shortcut),
            Arc::clone(&hotkey_enabled),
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

#[allow(clippy::too_many_arguments)]
fn supervisor_loop(
    models_dir: std::path::PathBuf,
    mut config: AppConfig,
    hotkey_shortcut: Arc<Mutex<ShortcutConfig>>,
    hotkey_enabled: Arc<AtomicBool>,
    _hotkey_listener: Option<HotkeyListener>,
    hotkey_rx: Receiver<HotkeyEvent>,
    cmd_rx: Receiver<ControllerCommand>,
    event_tx: Sender<ControllerEvent>,
    shutdown: Arc<AtomicBool>,
) {
    let model_manager = ModelManager::new(models_dir);
    let mut injector = TextInjector::new();
    let (transcript_tx, transcript_rx) = crossbeam_channel::unbounded::<TranscriptEvent>();

    let mut dictation_state = DictationState::Idle;
    let mut active_target = DictationTarget::Playground;
    let mut dictation_handle: Option<DictationHandle> = None;

    let start_session = |target: DictationTarget,
                         config: &AppConfig,
                         model_manager: &ModelManager,
                         dictation_state: &mut DictationState,
                         active_target: &mut DictationTarget,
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
        if !model_manager.is_vad_installed() {
            let _ = event_tx.send(ControllerEvent::Notice {
                message: "Silero VAD is not installed. Download it in Models.".to_string(),
                is_error: true,
            });
            return;
        }

        let lid_path = if config.auto_detect_language && model_manager.lid_path().exists() {
            Some(model_manager.lid_path())
        } else {
            None
        };

        let cfg = DictationConfig {
            asr_path: model_manager.model_path(&model_info),
            vad_path: model_manager.vad_path(),
            lid_path,
            language: config.language.clone(),
            auto_detect: config.auto_detect_language,
            threads: config.threads,
            beam_width: config.beam_width,
            input_device: config.input_device.clone(),
        };

        *active_target = target;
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
                        hotkey_enabled.store(new_cfg.global_shortcut_enabled, Ordering::Relaxed);
                        config = new_cfg;
                    }
                    Ok(ControllerCommand::Shutdown) | Err(_) => {
                        break;
                    }
                }
            }
            recv(hotkey_rx) -> msg => {
                if let Ok(ev) = msg {
                    if !config.global_shortcut_enabled {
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
                    match &ev {
                        TranscriptEvent::StateChanged(state) => {
                            dictation_state = *state;
                            if *state == DictationState::Idle {
                                dictation_handle = None;
                            }
                        }
                        TranscriptEvent::Commit(text) => {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() && active_target == DictationTarget::SystemWide {
                                let payload = if config.trailing_space {
                                    format!("{trimmed} ")
                                } else {
                                    trimmed.to_string()
                                };
                                if let Err(err) = injector.inject_text(&payload, config.injection_mode) {
                                    warn!("System-wide text injection failed: {err:#}");
                                    let _ = event_tx.send(ControllerEvent::Notice {
                                        message: format!("Text injection failed: {err}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                    let _ = event_tx.send(ControllerEvent::Transcript(ev));
                }
            }
            default(Duration::from_millis(50)) => {}
        }
    }

    if let Some(handle) = dictation_handle.take() {
        handle.stop();
    }
}
