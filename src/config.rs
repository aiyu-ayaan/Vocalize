use crate::types::{HotkeyMode, InjectionMode, ShortcutConfig, ThemePreference};
use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Persistent user configuration stored as JSON under XDG config dir.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Active ASR pack ID (e.g. "en-es-it-pt").
    pub active_model_id: String,
    /// Active language code within the pack (e.g. "en"), or "auto" with TinyLID.
    pub language: String,
    /// Whether to auto-detect language using TinyLID when available.
    pub auto_detect_language: bool,
    /// Whether the global shortcut is enabled for system-wide voice typing.
    pub global_shortcut_enabled: bool,
    /// Global shortcut combo (default Ctrl + Alt + Space).
    pub shortcut: ShortcutConfig,
    /// Toggle vs push-to-talk behavior.
    pub hotkey_mode: HotkeyMode,
    /// Strategy for injecting text into external apps.
    pub injection_mode: InjectionMode,
    /// Optional PulseAudio/PipeWire microphone source name (None = default mic).
    pub input_device: Option<String>,
    /// Number of CPU threads for TinyASR inference (0 = auto).
    pub threads: usize,
    /// Beam width for second-pass decoding (1 = greedy, 4 = default).
    pub beam_width: usize,
    /// Append trailing space after each committed utterance in system-wide mode.
    pub trailing_space: bool,
    /// Stream interim words directly at the focused cursor in real time while speaking.
    pub live_typing: bool,
    /// UI color theme preference (Auto follows system theme, Dark, or Light).
    pub theme: ThemePreference,
    /// Keep running in the background when the window is closed so global shortcuts stay active.
    pub run_in_background: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_model_id: "en-es-it-pt".to_string(),
            language: "en".to_string(),
            auto_detect_language: false,
            global_shortcut_enabled: true,
            shortcut: ShortcutConfig::default(),
            hotkey_mode: HotkeyMode::Toggle,
            injection_mode: InjectionMode::SmartAuto,
            input_device: None,
            threads: 0,
            beam_width: 4,
            trailing_space: true,
            live_typing: false,
            theme: ThemePreference::Auto,
            run_in_background: true,
        }
    }
}

/// Resolves standard XDG directories for Vocalize.
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let proj = ProjectDirs::from("io", "vocalize", "Vocalize")
            .context("unable to determine XDG project directories")?;
        let config_dir = proj.config_dir().to_path_buf();
        let data_dir = proj.data_dir().to_path_buf();
        let models_dir = data_dir.join("models");
        Ok(Self {
            config_dir,
            data_dir,
            models_dir,
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        fs::create_dir_all(&self.config_dir)
            .with_context(|| format!("failed to create {}", self.config_dir.display()))?;
        fs::create_dir_all(&self.models_dir)
            .with_context(|| format!("failed to create {}", self.models_dir.display()))?;
        Ok(())
    }
}

impl AppConfig {
    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read config {}", path.display()))?;
        serde_json::from_str(&raw).with_context(|| {
            // The next save overwrites the file, so keep what the user had.
            let _ = fs::copy(path, path.with_extension("json.bad"));
            format!("failed to parse config {}", path.display())
        })
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcut_is_ctrl_alt_space() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.shortcut.display_label(), "Ctrl + Alt + Space");
        assert!(cfg.global_shortcut_enabled);
        assert_eq!(cfg.active_model_id, "en-es-it-pt");
    }

    #[test]
    fn unreadable_config_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("vocalize_TEST_bad_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "{broken").unwrap();
        assert!(AppConfig::load_from(&path).is_err());
        assert_eq!(fs::read_to_string(dir.join("config.json.bad")).unwrap(), "{broken");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip_config_json() {
        let dir = std::env::temp_dir().join(format!("vocalize_cfg_test_{}", std::process::id()));
        let path = dir.join("config.json");
        let cfg = AppConfig {
            language: "de".to_string(),
            beam_width: 2,
            ..AppConfig::default()
        };
        cfg.save_to(&path).unwrap();
        let loaded = AppConfig::load_from(&path).unwrap();
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.beam_width, 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
