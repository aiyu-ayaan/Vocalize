use anyhow::{Context, Result, bail};
use crossbeam_channel::Sender;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// Number of samples per 40 ms frame at 16 kHz mono (matching TinyASR's frame unit).
pub const FRAME_SAMPLES: usize = 640;
/// Audio sample rate expected by TinyASR and Silero VAD.
pub const SAMPLE_RATE: u32 = 16_000;

/// Metadata for an audio input source reported by PipeWire / PulseAudio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioBackend {
    PwRecord,
    Parec,
    Arecord,
}

fn find_in_path(binary: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(binary);
        is_executable(&candidate)
    })
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn select_backend() -> Option<AudioBackend> {
    if find_in_path("pw-record") {
        Some(AudioBackend::PwRecord)
    } else if find_in_path("parec") {
        Some(AudioBackend::Parec)
    } else if find_in_path("arecord") {
        Some(AudioBackend::Arecord)
    } else {
        None
    }
}

/// Detects the preferred available audio capture backend.
#[cfg(not(target_os = "windows"))]
pub fn detect_audio_backend() -> String {
    match select_backend() {
        Some(AudioBackend::PwRecord) => "PipeWire (pw-record)".to_string(),
        Some(AudioBackend::Parec) => "PulseAudio (parec)".to_string(),
        Some(AudioBackend::Arecord) => "ALSA (arecord)".to_string(),
        None => "None (install pipewire, pulseaudio-utils, or alsa-utils)".to_string(),
    }
}

#[cfg(target_os = "windows")]
pub use crate::windows_backend::detect_audio_backend;

/// Lists available microphone input devices via `pactl`, filtering out `.monitor` loopback sources.
#[cfg(not(target_os = "windows"))]
pub fn list_input_devices() -> Vec<AudioDevice> {
    if let Ok(output) = Command::new("pactl").args(["list", "sources"]).output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let devices = parse_pactl_sources(&stdout);
            if !devices.is_empty() {
                return devices;
            }
        }
    }

    if let Ok(output) = Command::new("pactl")
        .args(["list", "short", "sources"])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            return parse_pactl_short_sources(&stdout);
        }
    }

    Vec::new()
}

pub(crate) fn parse_pactl_sources(output: &str) -> Vec<AudioDevice> {
    let mut devices = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_desc: Option<String> = None;

    let flush = |name: &mut Option<String>,
                 desc: &mut Option<String>,
                 devices: &mut Vec<AudioDevice>| {
        if let Some(n) = name.take() {
            let d = desc.take().unwrap_or_else(|| n.clone());
            if !n.ends_with(".monitor") && !n.contains(".monitor.") {
                devices.push(AudioDevice {
                    name: n,
                    description: d,
                });
            }
        } else {
            *desc = None;
        }
    };

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("Source #") {
            flush(&mut current_name, &mut current_desc, &mut devices);
        } else if let Some(rest) = trimmed.strip_prefix("Name:") {
            current_name = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Description:") {
            current_desc = Some(rest.trim().to_string());
        }
    }
    flush(&mut current_name, &mut current_desc, &mut devices);

    devices
}

pub(crate) fn parse_pactl_short_sources(output: &str) -> Vec<AudioDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 2 {
            let name = cols[1].trim();
            if !name.is_empty() && !name.ends_with(".monitor") && !name.contains(".monitor.") {
                devices.push(AudioDevice {
                    name: name.to_string(),
                    description: name.to_string(),
                });
            }
        }
    }
    devices
}

/// Computes normalized RMS level in `[0.0, 1.0]` for a frame of f32 audio samples.
pub(crate) fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt().clamp(0.0, 1.0)
}

/// Converts raw little-endian bytes to f32 samples (either `f32le` or `s16le`).
pub(crate) fn decode_frame(bytes: &[u8], is_i16: bool, out: &mut Vec<f32>) {
    out.clear();
    if is_i16 {
        out.reserve(bytes.len() / 2);
        for chunk in bytes.chunks_exact(2) {
            let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
            out.push((sample as f32 / 32768.0).clamp(-1.0, 1.0));
        }
    } else {
        out.reserve(bytes.len() / 4);
        for chunk in bytes.chunks_exact(4) {
            let sample = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            out.push(if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            });
        }
    }
}

/// Live 16 kHz mono audio capture backed by PipeWire (`pw-record`), PulseAudio (`parec`), or ALSA (`arecord`).
#[cfg(not(target_os = "windows"))]
pub struct AudioCapture {
    stop_flag: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    reader_thread: Option<JoinHandle<()>>,
}

#[cfg(target_os = "windows")]
pub use crate::windows_backend::{WinAudioCapture as AudioCapture, list_input_devices};

#[cfg(not(target_os = "windows"))]
impl AudioCapture {
    /// Starts capturing 16 kHz mono f32 audio in 640-sample (40 ms) frames.
    pub fn start(
        device: Option<&str>,
        sample_tx: Sender<Vec<f32>>,
        level_tx: Sender<f32>,
    ) -> Result<Self> {
        let backend = select_backend().context(
            "no supported audio capture tool found (install pipewire, pulseaudio-utils, or alsa-utils)",
        )?;

        let device = device.map(str::trim).filter(|d| !d.is_empty());

        let (mut cmd, is_i16) = match backend {
            AudioBackend::PwRecord => {
                let mut c = Command::new("pw-record");
                c.args(["--format=f32", "--rate=16000", "--channels=1", "--raw"]);
                if let Some(dev) = device {
                    c.arg(format!("--target={dev}"));
                }
                c.arg("-");
                (c, false)
            }
            AudioBackend::Parec => {
                let mut c = Command::new("parec");
                c.args(["--format=float32le", "--rate=16000", "--channels=1", "--raw"]);
                if let Some(dev) = device {
                    c.arg(format!("--device={dev}"));
                }
                (c, false)
            }
            AudioBackend::Arecord => {
                let mut c = Command::new("arecord");
                c.args(["-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"]);
                if let Some(dev) = device {
                    c.args(["-D", dev]);
                }
                (c, true)
            }
        };

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to spawn audio capture backend ({backend:?})"))?;

        let mut stdout = child
            .stdout
            .take()
            .context("failed to capture stdout from audio backend")?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_for_thread = Arc::clone(&stop_flag);
        let child_arc = Arc::new(Mutex::new(Some(child)));

        let frame_bytes = if is_i16 {
            FRAME_SAMPLES * 2
        } else {
            FRAME_SAMPLES * 4
        };

        let reader_thread = std::thread::Builder::new()
            .name("vocalize-audio".to_string())
            .spawn(move || {
                let mut raw = vec![0u8; frame_bytes];
                let mut samples = Vec::with_capacity(FRAME_SAMPLES);

                while !stop_for_thread.load(Ordering::Relaxed) {
                    let mut filled = 0;
                    while filled < frame_bytes {
                        if stop_for_thread.load(Ordering::Relaxed) {
                            return;
                        }
                        match stdout.read(&mut raw[filled..]) {
                            Ok(0) => {
                                // EOF from audio process; flush partial frame if any
                                if filled > 0 {
                                    decode_frame(&raw[..filled], is_i16, &mut samples);
                                    if !samples.is_empty() {
                                        let rms = compute_rms(&samples);
                                        let _ = level_tx.try_send(rms);
                                        let _ = sample_tx.send(std::mem::take(&mut samples));
                                    }
                                }
                                return;
                            }
                            Ok(n) => filled += n,
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(_) => return,
                        }
                    }

                    decode_frame(&raw, is_i16, &mut samples);
                    let rms = compute_rms(&samples);
                    let _ = level_tx.try_send(rms);

                    let frame = std::mem::replace(&mut samples, Vec::with_capacity(FRAME_SAMPLES));
                    if sample_tx.send(frame).is_err() {
                        return;
                    }
                }
            })
            .map_err(|e| {
                if let Ok(mut guard) = child_arc.lock() {
                    if let Some(mut c) = guard.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                e
            })
            .context("failed to spawn audio reader thread")?;

        if stop_flag.load(Ordering::Relaxed) {
            bail!("audio capture stopped immediately");
        }

        Ok(Self {
            stop_flag,
            child: child_arc,
            reader_thread: Some(reader_thread),
        })
    }

    /// Stops audio capture and cleans up the child process and reader thread.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(not(target_os = "windows"))]
impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pactl_sources_filters_monitors() {
        let sample = r#"
Source #42
	State: RUNNING
	Name: alsa_output.pci-0000_00_1f.3.analog-stereo.monitor
	Description: Monitor of Built-in Audio Analog Stereo
	Driver: PipeWire

Source #43
	State: IDLE
	Name: alsa_input.pci-0000_00_1f.3.analog-stereo
	Description: Built-in Audio Analog Stereo
	Driver: PipeWire

Source #44
	State: SUSPENDED
	Name: alsa_input.usb-Blue_Microphones-00.mono-fallback
	Description: Yeti Stereo Microphone Mono
"#;
        let devices = parse_pactl_sources(sample);
        assert_eq!(devices.len(), 2);
        assert_eq!(
            devices[0],
            AudioDevice {
                name: "alsa_input.pci-0000_00_1f.3.analog-stereo".to_string(),
                description: "Built-in Audio Analog Stereo".to_string(),
            }
        );
        assert_eq!(
            devices[1],
            AudioDevice {
                name: "alsa_input.usb-Blue_Microphones-00.mono-fallback".to_string(),
                description: "Yeti Stereo Microphone Mono".to_string(),
            }
        );
    }

    #[test]
    fn parse_pactl_short_sources_filters_monitors() {
        let sample = "\
42\talsa_output.pci.analog-stereo.monitor\tPipeWire\tfloat32le 2ch 48000Hz\tIDLE
43\talsa_input.pci.analog-stereo\tPipeWire\tfloat32le 2ch 48000Hz\tSUSPENDED
";
        let devices = parse_pactl_short_sources(sample);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "alsa_input.pci.analog-stereo");
    }

    #[test]
    fn rms_and_frame_decoding_behave_correctly() {
        assert_eq!(compute_rms(&[]), 0.0);
        assert_eq!(compute_rms(&[0.0; 640]), 0.0);
        assert!((compute_rms(&[0.5; 640]) - 0.5).abs() < 1e-6);
        assert_eq!(compute_rms(&[2.0; 16]), 1.0); // clamped to 1.0

        // f32le decode
        let mut f32_bytes = Vec::new();
        for v in [0.0f32, 0.25, -0.5, f32::NAN] {
            f32_bytes.extend_from_slice(&v.to_le_bytes());
        }
        let mut out = Vec::new();
        decode_frame(&f32_bytes, false, &mut out);
        assert_eq!(out, vec![0.0, 0.25, -0.5, 0.0]);

        // i16le decode
        let mut i16_bytes = Vec::new();
        for v in [0i16, 16384, -32768] {
            i16_bytes.extend_from_slice(&v.to_le_bytes());
        }
        decode_frame(&i16_bytes, true, &mut out);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[1] - 0.5).abs() < 1e-6);
        assert!((out[2] - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn detect_backend_returns_non_empty_string() {
        let backend = detect_audio_backend();
        assert!(!backend.is_empty());
    }
}
