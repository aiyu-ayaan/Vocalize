use crate::audio::{AudioCapture, SAMPLE_RATE, compute_rms};
use crate::types::{DictationState, ModelEngine, TranscriptEvent};
use anyhow::{Context, Result};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use transcribe_rs::onnx::moonshine::{MoonshineModel, MoonshineVariant};
use transcribe_rs::onnx::parakeet::ParakeetModel;
use transcribe_rs::onnx::sense_voice::SenseVoiceModel;
use transcribe_rs::onnx::Quantization;
use transcribe_rs::{SpeechModel, TranscribeOptions};

/// Minimum buffered audio (~1.5 s) before running TinyLID auto-detection.
const LID_MIN_SAMPLES: usize = (SAMPLE_RATE as usize) * 3 / 2;
/// Speech wanted within that audio, and how long to wait for it.
const LID_MIN_SPEECH: usize = SAMPLE_RATE as usize;
const LID_MAX_SAMPLES: usize = (SAMPLE_RATE as usize) * 5;

/// A working microphone sends a frame every 40 ms, also in silence. Bluetooth ones need a moment.
const MIC_TIMEOUT: Duration = Duration::from_secs(5);
const MIC_LOST: &str = "no sound from the microphone: check that it is connected, or choose another in Settings";

/// Configuration for a live dictation session.
#[derive(Debug, Clone)]
pub struct DictationConfig {
    pub engine: ModelEngine,
    pub asr_path: PathBuf,
    pub vad_path: PathBuf,
    pub lid_path: Option<PathBuf>,
    pub language: String,
    pub auto_detect: bool,
    pub threads: usize,
    pub beam_width: usize,
    pub input_device: Option<String>,
    /// When true, ONNX engines run pause-chunked live streaming (`Interim` + phrase `Commit`).
    pub live_streaming: bool,
}

/// Handle to a running background dictation worker.
pub struct DictationHandle {
    stop_flag: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl DictationHandle {
    /// Starts a live dictation session on a background thread.
    pub fn start(cfg: DictationConfig, event_tx: Sender<TranscriptEvent>) -> Result<Self> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(true));

        let stop_for_worker = Arc::clone(&stop_flag);
        let running_for_worker = Arc::clone(&running);

        let handle = std::thread::Builder::new()
            .name("vocalize-asr".to_string())
            .spawn(move || {
                // Without the Idle event below, a panic would leave the shortcut dead until restart.
                let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                    run_worker(cfg, &event_tx, &stop_for_worker)
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("speech recognition crashed")));
                if let Err(err) = result {
                    let _ = event_tx.send(TranscriptEvent::Error(format!("{err:#}")));
                }
                running_for_worker.store(false, Ordering::Release);
                let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::Idle));
            })
            .context("failed to spawn ASR worker thread")?;

        Ok(Self {
            stop_flag,
            running,
            worker: Mutex::new(Some(handle)),
        })
    }

    /// Signals the dictation worker to stop capturing, finalize via `session.finish()`,
    /// emit the final `Commit`, and transition back to `DictationState::Idle`.
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::Release);
    }

    /// Returns `true` while the dictation worker is still loading, listening, or finalizing.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
}

impl Drop for DictationHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

fn resolve_thread_count(requested: usize) -> usize {
    if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get().min(4))
            .unwrap_or(2)
    }
}

/// Formats TinyASR `Word` tokens into display text, honouring `Word::join` (no leading space).
pub fn format_words(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for word in words {
        if word.text.is_empty() {
            continue;
        }
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
    out
}

fn emit_tinyasr_events(events: Vec<tinyasr::Event>, event_tx: &Sender<TranscriptEvent>) {
    for ev in events {
        match ev {
            tinyasr::Event::Commit(words) | tinyasr::Event::Replace(words) => {
                let text = format_words(&words);
                if !text.is_empty() {
                    let _ = event_tx.send(TranscriptEvent::Commit(text));
                }
            }
            tinyasr::Event::Partial { open, tail } => {
                let combined: Vec<tinyasr::Word> = open.into_iter().chain(tail).collect();
                let text = format_words(&combined);
                let _ = event_tx.send(TranscriptEvent::Interim(text));
            }
            tinyasr::Event::Eou { .. } => {}
        }
    }
}

fn pick_fallback_language(configured: &str, model_langs: &[&str]) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
        if model_langs.iter().any(|&c| {
            c.eq_ignore_ascii_case(trimmed)
                || c.split(['-', '_'])
                    .next()
                    .is_some_and(|base| base.eq_ignore_ascii_case(trimmed))
        }) {
            return trimmed.to_string();
        }
    }
    model_langs
        .first()
        .copied()
        .unwrap_or("en")
        .to_string()
}

fn run_worker(
    cfg: DictationConfig,
    event_tx: &Sender<TranscriptEvent>,
    stop_flag: &AtomicBool,
) -> Result<()> {
    if cfg.engine != ModelEngine::TinyAsr {
        return run_onnx_worker(cfg, event_tx, stop_flag);
    }
    let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::LoadingModel));

    // Capture first, so speech during the model load isn't lost.
    let (sample_tx, sample_rx) = crossbeam_channel::unbounded::<Vec<f32>>();
    let (level_tx, level_rx) = crossbeam_channel::bounded::<f32>(32);

    let capture = AudioCapture::start(cfg.input_device.as_deref(), sample_tx, level_tx)
        .context("failed to start audio capture")?;

    let threads = resolve_thread_count(cfg.threads);

    let mut models = tinyasr::Models::load_file(&cfg.asr_path, &cfg.vad_path)
        .map_err(|e| anyhow::anyhow!("failed to load TinyASR models: {e}"))?;
    models.set_threads(threads);

    if stop_flag.load(Ordering::Acquire) {
        return Ok(());
    }

    let model_langs: Vec<String> = models.langs().into_iter().map(str::to_string).collect();
    let model_lang_refs: Vec<&str> = model_langs.iter().map(String::as_str).collect();

    let wants_auto = cfg.auto_detect
        || cfg.language.trim().is_empty()
        || cfg.language.trim().eq_ignore_ascii_case("auto");

    let lid_model = if wants_auto && model_lang_refs.len() > 1 {
        if let Some(ref lid_path) = cfg.lid_path {
            if lid_path.is_file() {
                match tinyasr::lid::Model::from_file(lid_path) {
                    Ok(mut lid) => {
                        if let Ok(vad_bytes) = std::fs::read(&cfg.vad_path) {
                            let _ = lid.set_vad(&vad_bytes);
                        }
                        lid.set_threads(threads);
                        Some(lid)
                    }
                    Err(e) => {
                        tracing::warn!("failed to load TinyLID model: {e}");
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let make_options = || tinyasr::Options {
        beam: cfg.beam_width.max(1),
        ..tinyasr::Options::default()
    };

    let mut session: Option<tinyasr::Session<'_>> = if lid_model.is_none() {
        let lang = pick_fallback_language(&cfg.language, &model_lang_refs);
        if wants_auto {
            let _ = event_tx.send(TranscriptEvent::LanguageDetected(lang.clone()));
        }
        let s = tinyasr::Session::new(&models, &lang, make_options())
            .map_err(|e| anyhow::anyhow!("failed to create TinyASR session: {e}"))?;
        Some(s)
    } else {
        None
    };

    let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::Listening));

    let mut lid_buffer: Vec<f32> = Vec::new();
    let mut lid_check_at = LID_MIN_SAMPLES;
    let mut last_frame = Instant::now();
    let mut mic_lost = false;

    while !stop_flag.load(Ordering::Acquire) {
        drain_levels(&level_rx, event_tx);

        match sample_rx.recv_timeout(Duration::from_millis(25)) {
            Ok(frame) => {
                last_frame = Instant::now();
                if let Some(ref mut s) = session {
                    let events = s.push(&frame);
                    emit_tinyasr_events(events, event_tx);
                } else if let Some(ref lid) = lid_model {
                    lid_buffer.extend_from_slice(&frame);
                    if lid_buffer.len() >= lid_check_at {
                        // Judging silence would fix the wrong language for the whole session.
                        let speech = lid
                            .speech(&lid_buffer)
                            .map_or(lid_buffer.len(), |speech| speech.len());
                        if speech == 0 {
                            lid_buffer.drain(..lid_buffer.len() - LID_MIN_SAMPLES / 2);
                            lid_check_at = LID_MIN_SAMPLES;
                            continue;
                        }
                        if speech < LID_MIN_SPEECH && lid_buffer.len() < LID_MAX_SAMPLES {
                            lid_check_at = lid_buffer.len() + SAMPLE_RATE as usize / 4;
                            continue;
                        }
                        let detected = lid
                            .detect(&lid_buffer, &model_lang_refs)
                            .map(|(lang, _prob)| lang)
                            .unwrap_or_else(|| {
                                pick_fallback_language(&cfg.language, &model_lang_refs)
                            });
                        let _ = event_tx.send(TranscriptEvent::LanguageDetected(detected.clone()));
                        let mut s = tinyasr::Session::new(&models, &detected, make_options())
                            .map_err(|e| anyhow::anyhow!("failed to create TinyASR session: {e}"))?;
                        let events = s.push(&lid_buffer);
                        emit_tinyasr_events(events, event_tx);
                        lid_buffer.clear();
                        session = Some(s);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) if last_frame.elapsed() < MIC_TIMEOUT => {}
            Err(_) => {
                mic_lost = true;
                break;
            }
        }
    }

    // Brief tail drain (~180 ms) after stop is requested so the final words still in the
    // PipeWire/PulseAudio buffer are captured before killing the audio subprocess.
    let tail_deadline = Instant::now() + Duration::from_millis(180);
    while Instant::now() < tail_deadline {
        drain_levels(&level_rx, event_tx);
        match sample_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(frame) => {
                if let Some(ref mut s) = session {
                    let events = s.push(&frame);
                    emit_tinyasr_events(events, event_tx);
                } else {
                    lid_buffer.extend_from_slice(&frame);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // Stop microphone capture before finalizing so no new frames arrive.
    capture.stop();
    drain_levels(&level_rx, event_tx);

    let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::Finalizing));

    // Drain any frames already queued in the channel.
    while let Ok(frame) = sample_rx.try_recv() {
        if let Some(ref mut s) = session {
            let events = s.push(&frame);
            emit_tinyasr_events(events, event_tx);
        } else {
            lid_buffer.extend_from_slice(&frame);
        }
    }

    // If stopped before LID reached LID_MIN_SAMPLES, still detect and transcribe what was buffered.
    if session.is_none() && !lid_buffer.is_empty() {
        let detected = lid_model
            .as_ref()
            .and_then(|lid| lid.detect(&lid_buffer, &model_lang_refs).map(|(l, _)| l))
            .unwrap_or_else(|| pick_fallback_language(&cfg.language, &model_lang_refs));
        let _ = event_tx.send(TranscriptEvent::LanguageDetected(detected.clone()));
        let mut s = tinyasr::Session::new(&models, &detected, make_options())
            .map_err(|e| anyhow::anyhow!("failed to create TinyASR session: {e}"))?;
        let events = s.push(&lid_buffer);
        emit_tinyasr_events(events, event_tx);
        session = Some(s);
    }

    if let Some(mut s) = session {
        let final_events = s.finish();
        emit_tinyasr_events(final_events, event_tx);
    }

    let _ = event_tx.send(TranscriptEvent::Interim(String::new()));
    let _ = event_tx.send(TranscriptEvent::AudioLevel(0.0));

    anyhow::ensure!(!mic_lost, MIC_LOST);
    Ok(())
}

type CachedOnnxModel = (ModelEngine, PathBuf, Box<dyn SpeechModel + Send>);

fn onnx_model_cache() -> &'static Mutex<Option<CachedOnnxModel>> {
    static CACHE: OnceLock<Mutex<Option<CachedOnnxModel>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn take_or_load_onnx_model(
    engine: ModelEngine,
    path: &PathBuf,
) -> Result<Box<dyn SpeechModel + Send>> {
    if let Ok(mut guard) = onnx_model_cache().lock() {
        if let Some((cached_eng, cached_path, model)) = guard.take() {
            if cached_eng == engine && &cached_path == path {
                return Ok(model);
            }
        }
    }

    let model: Box<dyn SpeechModel + Send> = match engine {
        ModelEngine::Parakeet => Box::new(
            ParakeetModel::load(path, &Quantization::Int8)
                .map_err(|e| anyhow::anyhow!("failed to load Parakeet ONNX model: {e}"))?,
        ),
        ModelEngine::Moonshine => Box::new(
            MoonshineModel::load(path, MoonshineVariant::Base, &Quantization::default())
                .map_err(|e| anyhow::anyhow!("failed to load Moonshine ONNX model: {e}"))?,
        ),
        ModelEngine::SenseVoice => Box::new(
            SenseVoiceModel::load(path, &Quantization::Int8)
                .map_err(|e| anyhow::anyhow!("failed to load SenseVoice ONNX model: {e}"))?,
        ),
        ModelEngine::TinyAsr => unreachable!("TinyAsr handled in run_worker"),
    };
    Ok(model)
}

fn return_onnx_model_to_cache(
    engine: ModelEngine,
    path: PathBuf,
    model: Box<dyn SpeechModel + Send>,
) {
    if let Ok(mut guard) = onnx_model_cache().lock() {
        *guard = Some((engine, path, model));
    }
}

/// Runs ONNX STT models (NVIDIA Parakeet V3, Moonshine Base, SenseVoice) via `transcribe-rs`.
/// Caches the loaded model across sessions so subsequent dictations start instantly.
fn run_onnx_worker(
    cfg: DictationConfig,
    event_tx: &Sender<TranscriptEvent>,
    stop_flag: &AtomicBool,
) -> Result<()> {
    let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::LoadingModel));

    // Start microphone capture immediately so speech spoken during initial model load isn't lost.
    let (sample_tx, sample_rx) = crossbeam_channel::unbounded::<Vec<f32>>();
    let (level_tx, level_rx) = crossbeam_channel::bounded::<f32>(32);

    let capture = AudioCapture::start(cfg.input_device.as_deref(), sample_tx, level_tx)
        .context("failed to start audio capture")?;

    let mut model = match take_or_load_onnx_model(cfg.engine, &cfg.asr_path) {
        Ok(m) => m,
        Err(err) => {
            capture.stop();
            return Err(err);
        }
    };

    let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::Listening));

    let lang = if cfg.auto_detect
        || cfg.language.trim().is_empty()
        || cfg.language.trim().eq_ignore_ascii_case("auto")
    {
        None
    } else {
        Some(cfg.language.clone())
    };
    let opts = TranscribeOptions {
        language: lang,
        ..Default::default()
    };

    const SPEECH_RMS_THRESHOLD: f32 = 0.002;
    const INTERIM_MIN_SAMPLES: usize = (SAMPLE_RATE as usize) * 8 / 10; // 0.8 s
    const INTERIM_STEP_SAMPLES: usize = (SAMPLE_RATE as usize) * 8 / 10; // re-decode every ~0.8 s
    const PAUSE_COMMIT_MS: u32 = 700; // commit phrase after ~700 ms silence
    const MAX_CHUNK_SAMPLES: usize = (SAMPLE_RATE as usize) * 10; // cap chunk at 10 s for O(1) CPU
    const FRAME_MS: u32 = 40;
    // Without live typing, still split long dictations: memory and decode time grow with length.
    const LONG_CHUNK_SAMPLES: usize = (SAMPLE_RATE as usize) * 30;

    tracing::info!(
        engine = ?cfg.engine,
        live_streaming = cfg.live_streaming,
        "ONNX worker listening"
    );

    let mut recorded: Vec<f32> = Vec::with_capacity(SAMPLE_RATE as usize * 10);
    let mut spoke_in_chunk = false;
    let mut silence_ms: u32 = 0;
    let mut samples_since_interim: usize = 0;
    let mut last_frame = Instant::now();
    let mut mic_lost = false;

    while !stop_flag.load(Ordering::Acquire) {
        drain_levels(&level_rx, event_tx);
        match sample_rx.recv_timeout(Duration::from_millis(25)) {
            Ok(frame) => {
                last_frame = Instant::now();
                // Drain any additional frames already buffered so audio stays caught up after inference.
                let mut batch = vec![frame];
                while let Ok(more) = sample_rx.try_recv() {
                    batch.push(more);
                }

                for f in batch {
                    let rms = compute_rms(&f);
                    if rms >= SPEECH_RMS_THRESHOLD {
                        spoke_in_chunk = true;
                        silence_ms = 0;
                    } else if spoke_in_chunk {
                        silence_ms = silence_ms.saturating_add(FRAME_MS);
                    }
                    samples_since_interim += f.len();
                    recorded.extend_from_slice(&f);
                }

                let (min_samples, max_samples) = if cfg.live_streaming {
                    (INTERIM_MIN_SAMPLES, MAX_CHUNK_SAMPLES)
                } else {
                    (LONG_CHUNK_SAMPLES, LONG_CHUNK_SAMPLES * 2)
                };
                // These engines invent words for silence, so never decode a chunk without speech.
                if !spoke_in_chunk {
                    if recorded.len() >= max_samples {
                        recorded.drain(..recorded.len() - INTERIM_MIN_SAMPLES / 2);
                    }
                    continue;
                }
                if recorded.len() >= min_samples {
                    let should_commit_phrase =
                        silence_ms >= PAUSE_COMMIT_MS || recorded.len() >= max_samples;
                    if should_commit_phrase {
                        match model.transcribe(&recorded, &opts) {
                            Ok(result) => {
                                let trimmed = result.text.trim();
                                if !trimmed.is_empty() {
                                    tracing::info!(
                                        engine = ?cfg.engine,
                                        chars = trimmed.len(),
                                        "ONNX chunk commit"
                                    );
                                    let _ =
                                        event_tx.send(TranscriptEvent::Commit(trimmed.to_string()));
                                }
                            }
                            Err(err) => {
                                let _ = event_tx.send(TranscriptEvent::Error(format!(
                                    "a phrase could not be transcribed: {err}"
                                )));
                            }
                        }
                        let _ = event_tx.send(TranscriptEvent::Interim(String::new()));
                        recorded.clear();
                        spoke_in_chunk = false;
                        silence_ms = 0;
                        samples_since_interim = 0;
                    } else if cfg.live_streaming && samples_since_interim >= INTERIM_STEP_SAMPLES {
                        samples_since_interim = 0;
                        if let Ok(result) = model.transcribe(&recorded, &opts) {
                            let trimmed = result.text.trim();
                            if !trimmed.is_empty() {
                                tracing::debug!(
                                    engine = ?cfg.engine,
                                    chars = trimmed.len(),
                                    "ONNX live interim"
                                );
                                let _ = event_tx.send(TranscriptEvent::Interim(trimmed.to_string()));
                            }
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) if last_frame.elapsed() < MIC_TIMEOUT => {}
            Err(_) => {
                mic_lost = true;
                break;
            }
        }
    }

    // Brief 180 ms tail drain so the final spoken words in the PipeWire buffer are captured.
    let tail_deadline = Instant::now() + Duration::from_millis(180);
    while Instant::now() < tail_deadline {
        drain_levels(&level_rx, event_tx);
        match sample_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(frame) => recorded.extend_from_slice(&frame),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    capture.stop();
    drain_levels(&level_rx, event_tx);
    let _ = event_tx.send(TranscriptEvent::StateChanged(DictationState::Finalizing));

    while let Ok(frame) = sample_rx.try_recv() {
        recorded.extend_from_slice(&frame);
    }

    let has_final_audio = recorded.len() >= 1600;

    let transcribe_res = if has_final_audio {
        let dur_secs = recorded.len() as f32 / SAMPLE_RATE as f32;
        tracing::info!(
            engine = ?cfg.engine,
            seconds = format_args!("{dur_secs:.2}"),
            "transcribing buffered audio with ONNX engine"
        );
        match model.transcribe(&recorded, &opts) {
            Ok(result) => {
                let trimmed = result.text.trim();
                tracing::info!(
                    engine = ?cfg.engine,
                    chars = trimmed.len(),
                    "ONNX transcription complete"
                );
                if !trimmed.is_empty() {
                    let _ = event_tx.send(TranscriptEvent::Commit(trimmed.to_string()));
                }
                Ok(())
            }
            Err(e) => Err(anyhow::anyhow!("ONNX transcription failed: {e}")),
        }
    } else {
        Ok(())
    };

    return_onnx_model_to_cache(cfg.engine, cfg.asr_path, model);

    let _ = event_tx.send(TranscriptEvent::Interim(String::new()));
    let _ = event_tx.send(TranscriptEvent::AudioLevel(0.0));
    transcribe_res?;
    anyhow::ensure!(!mic_lost, MIC_LOST);
    Ok(())
}

fn drain_levels(level_rx: &Receiver<f32>, event_tx: &Sender<TranscriptEvent>) {
    let mut latest = None;
    while let Ok(lvl) = level_rx.try_recv() {
        latest = Some(lvl);
    }
    if let Some(lvl) = latest {
        let _ = event_tx.send(TranscriptEvent::AudioLevel(lvl));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> tinyasr::Word {
        tinyasr::Word {
            text: text.to_string(),
            start: 0.0,
            end: 0.2,
            join,
        }
    }

    #[test]
    fn format_words_respects_join_flag() {
        let english = vec![word("Hello", false), word("world!", false)];
        assert_eq!(format_words(&english), "Hello world!");

        let cjk = vec![word("你", false), word("好", true), word("。", true)];
        assert_eq!(format_words(&cjk), "你好。");

        assert_eq!(format_words(&[]), "");
    }

    #[test]
    fn pick_fallback_language_matches_exact_base_or_first() {
        let langs = ["en", "es", "it", "pt"];
        assert_eq!(pick_fallback_language("es", &langs), "es");
        assert_eq!(pick_fallback_language("auto", &langs), "en");
        assert_eq!(pick_fallback_language("", &langs), "en");
        assert_eq!(pick_fallback_language("de", &langs), "en");

        let uz = ["uz-Latn", "uz-Cyrl"];
        assert_eq!(pick_fallback_language("uz", &uz), "uz");
    }

    #[test]
    fn start_with_missing_models_emits_error_and_returns_to_idle() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let cfg = DictationConfig {
            engine: ModelEngine::TinyAsr,
            asr_path: PathBuf::from("/nonexistent/model.tzf"),
            vad_path: PathBuf::from("/nonexistent/silero_vad.onnx"),
            lid_path: None,
            language: "en".to_string(),
            auto_detect: false,
            threads: 1,
            beam_width: 4,
            input_device: None,
            live_streaming: false,
        };

        let handle = DictationHandle::start(cfg, tx).unwrap();

        let mut saw_loading = false;
        let mut saw_error = false;
        let mut saw_idle = false;

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(TranscriptEvent::StateChanged(DictationState::LoadingModel)) => {
                    saw_loading = true;
                }
                Ok(TranscriptEvent::Error(_)) => {
                    saw_error = true;
                }
                Ok(TranscriptEvent::StateChanged(DictationState::Idle)) => {
                    saw_idle = true;
                    break;
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }

        assert!(saw_loading);
        assert!(saw_error);
        assert!(saw_idle);
        assert!(!handle.is_running());
    }
}
