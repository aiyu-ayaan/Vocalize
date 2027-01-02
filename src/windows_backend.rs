#![cfg(target_os = "windows")]

use crate::audio::{AudioDevice, FRAME_SAMPLES, SAMPLE_RATE, compute_rms};
use crate::types::{HotkeyEvent, InjectionMode, ShortcutConfig, SystemDiagnostics};
use anyhow::{Result, anyhow};
use crossbeam_channel::Sender;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows_sys::Win32::Media::Audio::{
    HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE,
    waveInAddBuffer, waveInClose, waveInGetDevCapsW, waveInGetNumDevs, waveInOpen,
    waveInPrepareHeader, waveInReset, waveInStart, waveInStop, waveInUnprepareHeader,
    WAVEINCAPSW,
};
use windows_sys::Win32::Media::MMSYSERR_NOERROR;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, SendInput, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_F1, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12,
    VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA,
    VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PAUSE, VK_PRIOR, VK_RCONTROL, VK_RETURN,
    VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};

// ============================================================================
// Windows Global Hotkey Listener (GetAsyncKeyState polling — works in any app)
// ============================================================================

pub fn parse_vk(name: &str) -> Option<i32> {
    let up = name.trim().to_ascii_uppercase();
    let vk: u16 = match up.as_str() {
        "SPACE" => VK_SPACE,
        "TAB" => VK_TAB,
        "ENTER" | "RETURN" => VK_RETURN,
        "BACKSPACE" => VK_BACK,
        "INSERT" | "INS" => VK_INSERT,
        "DELETE" | "DEL" => VK_DELETE,
        "PAUSE" => VK_PAUSE,
        "ESCAPE" | "ESC" => VK_ESCAPE,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PAGEUP" | "PGUP" => VK_PRIOR,
        "PAGEDOWN" | "PGDN" => VK_NEXT,
        "UP" | "ARROWUP" => VK_UP,
        "DOWN" | "ARROWDOWN" => VK_DOWN,
        "LEFT" | "ARROWLEFT" => VK_LEFT,
        "RIGHT" | "ARROWRIGHT" => VK_RIGHT,
        "GRAVE" | "BACKTICK" | "`" => VK_OEM_3,
        "MINUS" | "-" => VK_OEM_MINUS,
        "EQUAL" | "EQUALS" | "=" => VK_OEM_PLUS,
        "LEFTBRACE" | "OPENBRACKET" | "[" => VK_OEM_4,
        "RIGHTBRACE" | "CLOSEBRACKET" | "]" => VK_OEM_6,
        "BACKSLASH" | "\\" => VK_OEM_5,
        "SEMICOLON" | ";" => VK_OEM_1,
        "APOSTROPHE" | "QUOTE" | "'" => VK_OEM_7,
        "COMMA" | "," => VK_OEM_COMMA,
        "DOT" | "PERIOD" | "." => VK_OEM_PERIOD,
        "SLASH" | "/" => VK_OEM_2,
        "F1" => VK_F1,
        "F2" => VK_F2,
        "F3" => VK_F3,
        "F4" => VK_F4,
        "F5" => VK_F5,
        "F6" => VK_F6,
        "F7" => VK_F7,
        "F8" => VK_F8,
        "F9" => VK_F9,
        "F10" => VK_F10,
        "F11" => VK_F11,
        "F12" => VK_F12,
        s if s.len() == 1 => {
            let b = s.as_bytes()[0];
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                u16::from(b)
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(i32::from(vk))
}

fn is_vk_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

pub fn check_hotkey_access() -> (bool, String) {
    (true, "Win32 global keyboard input is available".to_string())
}

pub struct WinHotkeyListener {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    pub warning: Option<String>,
}

impl WinHotkeyListener {
    pub fn start(
        config: Arc<Mutex<ShortcutConfig>>,
        enabled: Arc<AtomicBool>,
        modifiers_held: Arc<AtomicBool>,
        tx: Sender<HotkeyEvent>,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        let handle = thread::Builder::new()
            .name("vocalize-win-hotkey".to_string())
            .spawn(move || {
                let mut active = false;
                while !stop_bg.load(Ordering::Relaxed) {
                    let ctrl = is_vk_down(i32::from(VK_CONTROL))
                        || is_vk_down(i32::from(VK_LCONTROL))
                        || is_vk_down(i32::from(VK_RCONTROL));
                    let alt = is_vk_down(i32::from(VK_MENU))
                        || is_vk_down(i32::from(VK_LMENU))
                        || is_vk_down(i32::from(VK_RMENU));
                    let shift = is_vk_down(i32::from(VK_SHIFT))
                        || is_vk_down(i32::from(VK_LSHIFT))
                        || is_vk_down(i32::from(VK_RSHIFT));
                    let super_k =
                        is_vk_down(i32::from(VK_LWIN)) || is_vk_down(i32::from(VK_RWIN));
                    modifiers_held.store(ctrl || alt || super_k, Ordering::Relaxed);

                    let is_enabled = enabled.load(Ordering::Relaxed);
                    let matched = if is_enabled {
                        let cfg = config.lock().map(|g| g.clone()).unwrap_or_default();
                        if let Some(trigger_vk) = parse_vk(&cfg.key) {
                            let trig = is_vk_down(trigger_vk);
                            ctrl == cfg.ctrl
                                && alt == cfg.alt
                                && shift == cfg.shift
                                && super_k == cfg.super_key
                                && trig
                        } else {
                            false
                        }
                    } else {
                        false
                    };

                    if matched && !active {
                        active = true;
                        let _ = tx.send(HotkeyEvent::Pressed);
                    } else if !matched && active {
                        active = false;
                        let _ = tx.send(HotkeyEvent::Released);
                    }

                    thread::sleep(Duration::from_millis(12));
                }
            })?;

        Ok(Self {
            stop,
            handle: Some(handle),
            warning: None,
        })
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for WinHotkeyListener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

// ============================================================================
// Windows Text Injector (Win32 SendInput with KEYEVENTF_UNICODE)
// ============================================================================

pub fn check_injector_access() -> (bool, String) {
    (true, "Win32 SendInput Unicode injection is available".to_string())
}

pub fn detect_clipboard_tool() -> String {
    "Win32 Clipboard".to_string()
}

pub fn gather_diagnostics(audio_backend: String) -> SystemDiagnostics {
    let (evdev_accessible, evdev_detail) = check_hotkey_access();
    let (uinput_accessible, uinput_detail) = check_injector_access();
    SystemDiagnostics {
        evdev_accessible,
        evdev_detail,
        uinput_accessible,
        uinput_detail,
        audio_backend,
        clipboard_tool: detect_clipboard_tool(),
    }
}

pub fn inject_text(text: &str, _mode: InjectionMode) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }

    let mut inputs: Vec<INPUT> = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        if unit == '\n' as u16 {
            for flags in [0u32, KEYEVENTF_KEYUP] {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_RETURN,
                            wScan: 0,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
            continue;
        }
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: unit,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
    }

    if inputs.is_empty() {
        return Ok(());
    }

    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent == 0 {
        return Err(anyhow!("Win32 SendInput returned 0 events sent"));
    }
    Ok(())
}

pub fn apply_live_diff(backspaces: usize, suffix: &str) -> Result<()> {
    if backspaces > 0 {
        let mut inputs: Vec<INPUT> = Vec::with_capacity(backspaces * 2);
        for _ in 0..backspaces {
            for flags in [0u32, KEYEVENTF_KEYUP] {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_BACK,
                            wScan: 0,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            );
        }
    }
    if !suffix.is_empty() {
        inject_text(suffix, InjectionMode::SmartAuto)?;
    }
    Ok(())
}

// ============================================================================
// Windows Audio Capture (Win32 waveIn 16 kHz mono 16-bit PCM -> f32)
// ============================================================================

pub fn detect_audio_backend() -> String {
    "Win32 WaveIn (16 kHz PCM)".to_string()
}

pub fn list_input_devices() -> Vec<AudioDevice> {
    let count = unsafe { waveInGetNumDevs() };
    let mut devices = Vec::new();
    for idx in 0..count {
        let mut caps: WAVEINCAPSW = unsafe { std::mem::zeroed() };
        let res = unsafe {
            waveInGetDevCapsW(idx as usize, &mut caps, size_of::<WAVEINCAPSW>() as u32)
        };
        if res == MMSYSERR_NOERROR {
            let sz_pname = caps.szPname;
            let len = sz_pname
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(sz_pname.len());
            let name = String::from_utf16_lossy(&sz_pname[..len]);
            devices.push(AudioDevice {
                name: idx.to_string(),
                description: name,
            });
        }
    }
    devices
}

pub struct WinAudioCapture {
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl WinAudioCapture {
    pub fn start(
        device: Option<&str>,
        sample_tx: Sender<Vec<f32>>,
        level_tx: Sender<f32>,
    ) -> Result<Self> {
        let dev_id: u32 = device
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(WAVE_MAPPER);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        let reader = thread::Builder::new()
            .name("vocalize-win-audio".to_string())
            .spawn(move || {
                let format = WAVEFORMATEX {
                    wFormatTag: WAVE_FORMAT_PCM as u16,
                    nChannels: 1,
                    nSamplesPerSec: SAMPLE_RATE,
                    nAvgBytesPerSec: SAMPLE_RATE * 2,
                    nBlockAlign: 2,
                    wBitsPerSample: 16,
                    cbSize: 0,
                };

                let mut hwi: HWAVEIN = std::ptr::null_mut();
                let res = unsafe { waveInOpen(&mut hwi, dev_id, &format, 0, 0, 0) };
                if res != MMSYSERR_NOERROR {
                    tracing::error!("waveInOpen failed with code {res}");
                    return;
                }

                const NUM_BUFS: usize = 4;
                let mut pcm_bufs: Vec<Vec<i16>> =
                    (0..NUM_BUFS).map(|_| vec![0i16; FRAME_SAMPLES]).collect();
                let mut headers: Vec<WAVEHDR> = pcm_bufs
                    .iter_mut()
                    .map(|buf| WAVEHDR {
                        lpData: buf.as_mut_ptr().cast(),
                        dwBufferLength: (FRAME_SAMPLES * 2) as u32,
                        dwBytesRecorded: 0,
                        dwUser: 0,
                        dwFlags: 0,
                        dwLoops: 0,
                        lpNext: std::ptr::null_mut(),
                        reserved: 0,
                    })
                    .collect();

                unsafe {
                    for hdr in &mut headers {
                        waveInPrepareHeader(hwi, hdr, size_of::<WAVEHDR>() as u32);
                        waveInAddBuffer(hwi, hdr, size_of::<WAVEHDR>() as u32);
                    }
                    waveInStart(hwi);
                }

                while !stop_bg.load(Ordering::Relaxed) {
                    let mut any_ready = false;
                    for (i, hdr) in headers.iter_mut().enumerate() {
                        if (hdr.dwFlags & WHDR_DONE) != 0 {
                            any_ready = true;
                            let n = (hdr.dwBytesRecorded as usize / 2).min(FRAME_SAMPLES);
                            if n > 0 {
                                let samples: Vec<f32> = pcm_bufs[i][..n]
                                    .iter()
                                    .map(|&s| f32::from(s) / 32768.0)
                                    .collect();
                                let rms = compute_rms(&samples);
                                let _ = level_tx.try_send(rms);
                                if sample_tx.send(samples).is_err() {
                                    stop_bg.store(true, Ordering::SeqCst);
                                    break;
                                }
                            }
                            hdr.dwBytesRecorded = 0;
                            unsafe {
                                waveInAddBuffer(hwi, hdr, size_of::<WAVEHDR>() as u32);
                            }
                        }
                    }
                    if !any_ready {
                        thread::sleep(Duration::from_millis(8));
                    }
                }

                unsafe {
                    waveInStop(hwi);
                    waveInReset(hwi);
                    for hdr in &mut headers {
                        waveInUnprepareHeader(hwi, hdr, size_of::<WAVEHDR>() as u32);
                    }
                    waveInClose(hwi);
                }
            })?;

        Ok(Self {
            stop,
            reader: Some(reader),
        })
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}

impl Drop for WinAudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}
