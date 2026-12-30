use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Base URL for raw model files on Hugging Face.
pub const HF_MODELS_BASE_URL: &str =
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models";

/// Navigation sections in the Vocalize UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavSection {
    #[default]
    Playground,
    Models,
    Settings,
}

/// UI color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreference {
    /// Follow the operating system / desktop environment theme automatically.
    #[default]
    Auto,
    /// Always use dark theme.
    Dark,
    /// Always use light theme.
    Light,
}

/// How the global shortcut controls recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HotkeyMode {
    /// Press shortcut once to start listening, press again to stop.
    #[default]
    Toggle,
    /// Hold shortcut while speaking, release to stop.
    PushToTalk,
}

/// Strategy for injecting transcribed text into the active external app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InjectionMode {
    /// Direct uinput keystrokes for pure ASCII; clipboard + Ctrl+V for Unicode.
    #[default]
    SmartAuto,
    /// Always copy to clipboard and paste with Ctrl+V.
    ClipboardPaste,
    /// Always type via virtual uinput keyboard (ASCII only).
    DirectUinput,
}

/// Configurable global shortcut definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutConfig {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    /// Key name such as "Space", "V", "F9".
    pub key: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            super_key: false,
            key: "Space".to_string(),
        }
    }
}

impl ShortcutConfig {
    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.super_key {
            parts.push("Super");
        }
        parts.push(self.key.as_str());
        parts.join(" + ")
    }
}

/// Kind of downloadable artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelKind {
    AsrPack,
    Vad,
    Lid,
    Paragraph,
}

/// Inference runtime backing an ASR model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModelEngine {
    #[default]
    TinyAsr,
    Parakeet,
    Moonshine,
    SenseVoice,
}

impl ModelEngine {
    pub fn display_badge(&self) -> &'static str {
        match self {
            Self::TinyAsr => "TinyASR",
            Self::Parakeet => "Parakeet ONNX",
            Self::Moonshine => "Moonshine ONNX",
            Self::SenseVoice => "SenseVoice ONNX",
        }
    }

    /// Returns true if the engine natively streams token-by-token (`TinyAsr`),
    /// or false if it is a batch engine that uses pause-chunked streaming for Live Typing.
    pub fn supports_native_streaming(&self) -> bool {
        matches!(self, Self::TinyAsr)
    }
}

/// Metadata for a single downloadable model pack in the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// Unique identifier, e.g. "en-es-it-pt" or "parakeet-tdt-0.6b-v3".
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// File name under `models/` on Hugging Face (for single-file TinyASR packs).
    pub remote_filename: String,
    /// Local file name or directory name stored under `~/.local/share/vocalize/models/`.
    pub local_filename: String,
    /// Approximate download size in bytes.
    pub compressed_bytes: u64,
    /// Language codes supported by this pack (empty for VAD/LID/Paragraph).
    pub languages: Vec<String>,
    /// Model role.
    pub kind: ModelKind,
    /// Inference engine (TinyASR streaming vs ONNX models via transcribe-rs).
    #[serde(default)]
    pub engine: ModelEngine,
    /// For directory-based ONNX models: list of `(download_url, local_relative_filename)`.
    #[serde(default)]
    pub files: Vec<(String, String)>,
}

impl ModelInfo {
    pub fn download_url(&self) -> String {
        format!("{}/{}", HF_MODELS_BASE_URL, self.remote_filename)
    }

    pub fn size_mb(&self) -> f64 {
        self.compressed_bytes as f64 / (1024.0 * 1024.0)
    }
}

/// Progress update emitted during model downloads.
#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Started {
        model_id: String,
        total_bytes: Option<u64>,
    },
    Progress {
        model_id: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Decompressing {
        model_id: String,
    },
    Completed {
        model_id: String,
        path: PathBuf,
    },
    Failed {
        model_id: String,
        error: String,
    },
}

/// Live state of the voice recognition pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DictationState {
    #[default]
    Idle,
    LoadingModel,
    Listening,
    Finalizing,
}

/// Where transcribed text is sent during an active session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DictationTarget {
    /// Text appears only inside the Vocalize Playground editor.
    #[default]
    Playground,
    /// Text is injected into whichever external app currently has focus (e.g. Chrome).
    SystemWide,
}

/// Events emitted from the ASR engine to the UI / injector.
#[derive(Debug, Clone)]
pub enum TranscriptEvent {
    /// Live partial hypothesis for the current open sentence.
    Interim(String),
    /// Finalized sentence or phrase ready to commit/inject.
    Commit(String),
    /// Audio input RMS level in [0.0, 1.0].
    AudioLevel(f32),
    /// Detected language code when TinyLID auto-detection runs.
    LanguageDetected(String),
    /// Pipeline status changed.
    StateChanged(DictationState),
    /// Recoverable error message to surface in the UI.
    Error(String),
}

/// Events emitted by the global hotkey listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    Pressed,
    Released,
}

/// Characters of Chinese and Japanese, which are written without spaces.
pub fn is_spaceless(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}' | '\u{20000}'..='\u{3FFFF}')
}

/// Appends a recognised phrase. Chinese and Japanese are written without spaces,
/// so between two such characters none is added.
pub fn append_phrase(text: &mut String, phrase: &str) {
    let phrase = phrase.trim();
    if let (Some(last), Some(first)) = (text.chars().last(), phrase.chars().next())
        && !last.is_whitespace()
        && !(is_spaceless(last) && is_spaceless(first))
    {
        text.push(' ');
    }
    text.push_str(phrase);
}

/// Words in any script, also in those that put no spaces between them.
pub fn count_words(text: &str) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    text.unicode_words().count()
}

/// Diagnostic status of host Linux capabilities.
#[derive(Debug, Clone, Default)]
pub struct SystemDiagnostics {
    pub evdev_accessible: bool,
    pub evdev_detail: String,
    pub uinput_accessible: bool,
    pub uinput_detail: String,
    pub audio_backend: String,
    pub clipboard_tool: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_join_as_their_script_is_written() {
        let join = |a: &str, b: &str| {
            let mut text = a.to_owned();
            append_phrase(&mut text, b);
            text
        };
        assert_eq!(join("", " hello "), "hello");
        assert_eq!(join("hello", "world"), "hello world");
        assert_eq!(join("line\n", "next"), "line\nnext");
        assert_eq!(join("\u{4F60}\u{597D}\u{3002}", "\u{8C22}"), "\u{4F60}\u{597D}\u{3002}\u{8C22}");
        assert_eq!(join("\u{0646}\u{0645}", "\u{0622}\u{067E}"), "\u{0646}\u{0645} \u{0622}\u{067E}");
        assert_eq!(count_words("ask not, what"), 3);
        assert_eq!(count_words("\u{4F60}\u{597D}"), 2);
    }
}
