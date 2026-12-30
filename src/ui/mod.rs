mod kit;
mod models_view;
mod playground;
mod settings_view;

use crate::audio::{self, AudioDevice};
use crate::config::{AppConfig, AppPaths};
use crate::controller::{BackgroundController, ControllerEvent};
use crate::injector;
use crate::models::{self, ModelManager};
use crate::theme;
use crate::types::{
    DictationState, DictationTarget, DownloadEvent, ModelEngine, ModelInfo, ModelKind, NavSection,
    SystemDiagnostics, ThemePreference, TranscriptEvent,
};
use crossbeam_channel::{Receiver, Sender};
use egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, ViewportCommand,
};
use kit::Palette;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

// ============================================================================
// Custom Vector Painter Icons (zero emojis!)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconKind {
    Mic,
    Stop,
    Download,
    Trash,
    Check,
    Copy,
    Alert,
}

pub(crate) fn paint_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.11).clamp(1.4, 2.2), color);

    match kind {
        IconKind::Mic => {
            // Capsule body
            let cap_w = s * 0.34;
            let cap_h = s * 0.48;
            let cap_rect = Rect::from_center_size(
                Pos2::new(c.x, c.y - s * 0.10),
                Vec2::new(cap_w, cap_h),
            );
            painter.rect_stroke(
                cap_rect,
                CornerRadius::same((cap_w * 0.5).round() as u8),
                stroke,
                StrokeKind::Middle,
            );
            // U-shaped cradle arc
            let r = s * 0.30;
            let arc_center = Pos2::new(c.x, c.y - s * 0.04);
            let mut pts = Vec::with_capacity(13);
            for i in 0..=12 {
                let angle = std::f32::consts::PI * (i as f32 / 12.0);
                pts.push(Pos2::new(
                    arc_center.x - r * angle.cos(),
                    arc_center.y + r * angle.sin(),
                ));
            }
            painter.add(Shape::line(pts, stroke));
            // Stem + base
            painter.line_segment(
                [
                    Pos2::new(c.x, arc_center.y + r),
                    Pos2::new(c.x, c.y + s * 0.42),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.18, c.y + s * 0.42),
                    Pos2::new(c.x + s * 0.18, c.y + s * 0.42),
                ],
                stroke,
            );
        }
        IconKind::Stop => {
            let sq = Rect::from_center_size(c, Vec2::splat(s * 0.56));
            painter.rect_filled(sq, CornerRadius::same(3), color);
        }
        IconKind::Download => {
            // Down arrow + tray
            painter.line_segment(
                [Pos2::new(c.x, c.y - s * 0.38), Pos2::new(c.x, c.y + s * 0.16)],
                stroke,
            );
            painter.add(Shape::line(
                vec![
                    Pos2::new(c.x - s * 0.22, c.y - s * 0.04),
                    Pos2::new(c.x, c.y + s * 0.18),
                    Pos2::new(c.x + s * 0.22, c.y - s * 0.04),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    Pos2::new(c.x - s * 0.36, c.y + s * 0.22),
                    Pos2::new(c.x - s * 0.36, c.y + s * 0.38),
                    Pos2::new(c.x + s * 0.36, c.y + s * 0.38),
                    Pos2::new(c.x + s * 0.36, c.y + s * 0.22),
                ],
                stroke,
            ));
        }
        IconKind::Trash => {
            // Lid
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.36, c.y - s * 0.22),
                    Pos2::new(c.x + s * 0.36, c.y - s * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.14, c.y - s * 0.36),
                    Pos2::new(c.x + s * 0.14, c.y - s * 0.36),
                ],
                stroke,
            );
            // Can body
            let body = Rect::from_min_max(
                Pos2::new(c.x - s * 0.26, c.y - s * 0.22),
                Pos2::new(c.x + s * 0.26, c.y + s * 0.38),
            );
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Middle);
            // Vertical ribs
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.09, c.y - s * 0.08),
                    Pos2::new(c.x - s * 0.09, c.y + s * 0.24),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.09, c.y - s * 0.08),
                    Pos2::new(c.x + s * 0.09, c.y + s * 0.24),
                ],
                stroke,
            );
        }
        IconKind::Check => {
            painter.add(Shape::line(
                vec![
                    Pos2::new(c.x - s * 0.32, c.y + s * 0.02),
                    Pos2::new(c.x - s * 0.08, c.y + s * 0.26),
                    Pos2::new(c.x + s * 0.34, c.y - s * 0.24),
                ],
                stroke,
            ));
        }
        IconKind::Copy => {
            let back = Rect::from_min_max(
                Pos2::new(c.x - s * 0.34, c.y - s * 0.34),
                Pos2::new(c.x + s * 0.14, c.y + s * 0.14),
            );
            let front = Rect::from_min_max(
                Pos2::new(c.x - s * 0.14, c.y - s * 0.14),
                Pos2::new(c.x + s * 0.34, c.y + s * 0.34),
            );
            painter.rect_stroke(back, CornerRadius::same(2), stroke, StrokeKind::Middle);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, StrokeKind::Middle);
        }
        IconKind::Alert => {
            let top = Pos2::new(c.x, c.y - s * 0.38);
            let bl = Pos2::new(c.x - s * 0.40, c.y + s * 0.34);
            let br = Pos2::new(c.x + s * 0.40, c.y + s * 0.34);
            painter.add(Shape::closed_line(vec![top, br, bl], stroke));
            painter.line_segment(
                [Pos2::new(c.x, c.y - s * 0.12), Pos2::new(c.x, c.y + s * 0.10)],
                stroke,
            );
            painter.circle_filled(Pos2::new(c.x, c.y + s * 0.22), (s * 0.055).max(1.2), color);
        }
    }
}

pub(crate) fn draw_icon(ui: &mut Ui, size: f32, kind: IconKind, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, kind, color);
}

// ============================================================================
// Application State & Runtime Wiring
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ModelFilter {
    #[default]
    All,
    Installed,
    AsrPacks,
    Helpers,
}

pub(crate) struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub decompressing: bool,
    pub cancel: Arc<AtomicBool>,
}

impl DownloadProgress {
    /// Downloaded share from 0 to 1; 0 while the size is unknown.
    pub fn fraction(&self) -> f32 {
        self.total_bytes
            .filter(|&total| total > 0)
            .map_or(0.0, |total| {
                (self.downloaded_bytes as f32 / total as f32).clamp(0.0, 1.0)
            })
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ShortcutCaptureState {
    pub captured: Option<crate::types::ShortcutConfig>,
    pub super_key: bool,
}

pub struct VocalizeApp {
    pub(crate) paths: AppPaths,
    pub(crate) config: AppConfig,
    pub(crate) dark_mode: bool,
    last_theme_check: Instant,
    force_quit: bool,
    pub(crate) active_section: NavSection,

    // Models & Downloads
    pub(crate) model_manager: ModelManager,
    pub(crate) catalog: Vec<ModelInfo>,
    pub(crate) model_search: String,
    pub(crate) model_filter: ModelFilter,
    pub(crate) active_downloads: HashMap<String, DownloadProgress>,
    download_tx: Sender<DownloadEvent>,
    download_rx: Receiver<DownloadEvent>,

    // Dictation & Transcript (driven by independent BackgroundController thread)
    controller: BackgroundController,
    pub(crate) dictation_state: DictationState,
    pub(crate) dictation_target: DictationTarget,
    pub(crate) active_target: DictationTarget,
    pub(crate) committed_transcript: String,
    pub(crate) transcript_cursor_to_end: bool,
    pub(crate) interim_transcript: String,
    pub(crate) last_spoken_snippet: String,
    pub(crate) detected_language: Option<String>,
    pub(crate) audio_level: f32,
    pub(crate) level_history: VecDeque<f32>,
    pub(crate) hotkey_warning: Option<String>,

    // Hardware & Diagnostics
    pub(crate) input_devices: Vec<AudioDevice>,
    pub(crate) diagnostics: SystemDiagnostics,

    // Interactive shortcut capture modal state
    pub(crate) shortcut_capture: Option<ShortcutCaptureState>,

    // Transient UI feedback banner
    pub(crate) status_banner: Option<(String, bool)>,
    status_banner_at: Option<Instant>,
}

impl VocalizeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: AppPaths, config: AppConfig) -> Self {
        let egui_dark_hint = cc
            .egui_ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark);
        let dark_mode = theme::resolve_dark_mode(config.theme, egui_dark_hint);
        kit::install_fonts(&cc.egui_ctx);
        kit::apply_visuals(&cc.egui_ctx, dark_mode);

        let model_manager = ModelManager::new(paths.models_dir.clone());
        let catalog = models::catalog();

        let (download_tx, download_rx) = crossbeam_channel::unbounded();

        let controller = BackgroundController::start(
            AppPaths {
                config_dir: paths.config_dir.clone(),
                data_dir: paths.data_dir.clone(),
                models_dir: paths.models_dir.clone(),
            },
            config.clone(),
        );
        let hotkey_warning = controller.hotkey_warning.clone();

        let input_devices = audio::list_input_devices();
        let diagnostics = injector::gather_diagnostics(audio::detect_audio_backend());

        let mut level_history = VecDeque::with_capacity(48);
        level_history.resize(48, 0.0);

        Self {
            paths,
            config,
            dark_mode,
            last_theme_check: Instant::now(),
            force_quit: false,
            active_section: NavSection::Playground,
            model_manager,
            catalog,
            model_search: String::new(),
            model_filter: ModelFilter::All,
            active_downloads: HashMap::new(),
            download_tx,
            download_rx,
            controller,
            dictation_state: DictationState::Idle,
            dictation_target: DictationTarget::Playground,
            active_target: DictationTarget::Playground,
            committed_transcript: String::new(),
            transcript_cursor_to_end: false,
            interim_transcript: String::new(),
            last_spoken_snippet: String::new(),
            detected_language: None,
            audio_level: 0.0,
            level_history,
            hotkey_warning,
            input_devices,
            diagnostics,
            shortcut_capture: None,
            status_banner: None,
            status_banner_at: None,
        }
    }

    pub(crate) fn set_theme_preference(&mut self, ctx: &egui::Context, pref: ThemePreference) {
        self.config.theme = pref;
        let egui_dark_hint = ctx.system_theme().map(|t| t == egui::Theme::Dark);
        let dark = theme::resolve_dark_mode(pref, egui_dark_hint);
        if dark != self.dark_mode {
            self.dark_mode = dark;
            kit::apply_visuals(ctx, dark);
        }
        self.last_theme_check = Instant::now();
        self.save_config();
    }

    fn refresh_auto_theme_if_needed(&mut self, ctx: &egui::Context) {
        if self.config.theme != ThemePreference::Auto {
            return;
        }
        if self.last_theme_check.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_theme_check = Instant::now();
        let egui_dark_hint = ctx.system_theme().map(|t| t == egui::Theme::Dark);
        let dark = theme::resolve_dark_mode(ThemePreference::Auto, egui_dark_hint);
        if dark != self.dark_mode {
            self.dark_mode = dark;
            kit::apply_visuals(ctx, dark);
        }
    }

    pub(crate) fn set_banner(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_banner = Some((msg.into(), is_error));
        self.status_banner_at = Some(Instant::now());
    }

    pub(crate) fn save_config(&mut self) {
        let path = self.paths.config_file();
        if let Err(err) = self.config.save_to(&path) {
            tracing::warn!("failed to save config: {err:#}");
            self.set_banner(format!("Failed to save config: {err}"), true);
        }
        self.controller.update_config(self.config.clone());
    }

    pub(crate) fn open_shortcut_capture(&mut self) {
        self.shortcut_capture = Some(ShortcutCaptureState {
            captured: None,
            super_key: false,
        });
        self.controller.set_hotkey_paused(true);
    }

    pub(crate) fn close_shortcut_capture(&mut self) {
        self.shortcut_capture = None;
        self.controller.set_hotkey_paused(false);
    }

    pub(crate) fn apply_captured_shortcut(&mut self, shortcut: crate::types::ShortcutConfig) {
        let label = shortcut.display_label();
        self.config.shortcut = shortcut;
        self.shortcut_capture = None;
        self.controller.set_hotkey_paused(false);
        self.save_config();
        self.set_banner(format!("Global shortcut updated to {label}"), false);
    }

    pub(crate) fn active_model_info(&self) -> Option<&ModelInfo> {
        self.catalog
            .iter()
            .find(|m| m.id == self.config.active_model_id)
    }

    pub(crate) fn is_active_model_installed(&self) -> bool {
        self.active_model_info()
            .is_some_and(|m| self.model_manager.is_installed(m))
    }

    pub(crate) fn is_tinylid_installed(&self) -> bool {
        self.catalog
            .iter()
            .find(|m| m.id == "tinylid")
            .is_some_and(|m| self.model_manager.is_installed(m))
    }

    pub(crate) fn refresh_devices(&mut self) {
        self.input_devices = audio::list_input_devices();
    }

    pub(crate) fn refresh_diagnostics(&mut self) {
        self.diagnostics = injector::gather_diagnostics(audio::detect_audio_backend());
    }

    pub(crate) fn start_download(&mut self, info: ModelInfo) {
        if self.active_downloads.contains_key(&info.id) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_downloads.insert(
            info.id.clone(),
            DownloadProgress {
                downloaded_bytes: 0,
                total_bytes: Some(info.compressed_bytes),
                decompressing: false,
                cancel: Arc::clone(&cancel),
            },
        );
        self.model_manager
            .download_model_async(info.clone(), self.download_tx.clone(), cancel);

        // Automatically ensure Silero VAD is downloaded alongside any TinyASR pack
        if info.kind == ModelKind::AsrPack
            && info.engine == ModelEngine::TinyAsr
            && !self.model_manager.is_vad_installed()
            && !self.active_downloads.contains_key("silero_vad")
        {
            let vad = ModelManager::vad_info();
            let vad_cancel = Arc::new(AtomicBool::new(false));
            self.active_downloads.insert(
                vad.id.clone(),
                DownloadProgress {
                    downloaded_bytes: 0,
                    total_bytes: Some(vad.compressed_bytes),
                    decompressing: false,
                    cancel: Arc::clone(&vad_cancel),
                },
            );
            self.model_manager
                .download_model_async(vad, self.download_tx.clone(), vad_cancel);
        }
    }

    pub(crate) fn cancel_download(&mut self, model_id: &str) {
        if let Some(progress) = self.active_downloads.get(model_id) {
            progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn select_active_model(&mut self, info: &ModelInfo) {
        self.config.active_model_id = info.id.clone();
        if !info.languages.is_empty()
            && !info
                .languages
                .iter()
                .any(|l| l.eq_ignore_ascii_case(&self.config.language))
        {
            self.config.language = info.languages[0].clone();
        }
        self.save_config();
        self.set_banner(format!("Active model set to {}", info.id), false);
    }

    pub(crate) fn start_dictation(&mut self, target: DictationTarget) {
        if self.dictation_state != DictationState::Idle {
            return;
        }
        self.active_target = target;
        self.interim_transcript.clear();
        self.last_spoken_snippet.clear();
        self.detected_language = None;
        self.controller.start_dictation(target);
    }

    pub(crate) fn stop_dictation(&mut self) {
        self.controller.stop_dictation();
    }

    fn poll_events(&mut self) {
        // 1. Events from the always-on background dictation controller
        while let Ok(ev) = self.controller.event_rx.try_recv() {
            match ev {
                ControllerEvent::TargetChanged(target) => {
                    self.active_target = target;
                }
                ControllerEvent::HotkeyTriggered(_) => {}
                ControllerEvent::Notice { message, is_error } => {
                    self.set_banner(message, is_error);
                }
                ControllerEvent::Transcript(tev) => match tev {
                    TranscriptEvent::Interim(text) => {
                        if self.active_target == DictationTarget::Playground {
                            self.interim_transcript = text;
                        }
                    }
                    TranscriptEvent::Commit(text) => {
                        if self.active_target == DictationTarget::Playground {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                if !self.committed_transcript.is_empty()
                                    && !self.committed_transcript.ends_with(char::is_whitespace)
                                {
                                    self.committed_transcript.push(' ');
                                }
                                self.committed_transcript.push_str(trimmed);
                                self.transcript_cursor_to_end = true;
                                self.last_spoken_snippet = trimmed.to_string();
                            }
                            self.interim_transcript.clear();
                        }
                    }
                    TranscriptEvent::AudioLevel(level) => {
                        let visual = (level * 3.2).clamp(0.0, 1.0);
                        self.audio_level = self.audio_level * 0.45 + visual * 0.55;
                        if self.level_history.len() >= 48 {
                            self.level_history.pop_front();
                        }
                        self.level_history.push_back(self.audio_level);
                    }
                    TranscriptEvent::LanguageDetected(lang) => {
                        self.detected_language = Some(lang);
                    }
                    TranscriptEvent::StateChanged(state) => {
                        self.dictation_state = state;
                        if state == DictationState::Idle {
                            self.audio_level = 0.0;
                            self.last_spoken_snippet.clear();
                        }
                    }
                    TranscriptEvent::Error(msg) => {
                        self.set_banner(msg, true);
                    }
                },
            }
        }

        // 3. Model download events
        while let Ok(ev) = self.download_rx.try_recv() {
            match ev {
                DownloadEvent::Started {
                    model_id,
                    total_bytes,
                } => {
                    if let Some(p) = self.active_downloads.get_mut(&model_id) {
                        p.total_bytes = total_bytes.or(p.total_bytes);
                    }
                }
                DownloadEvent::Progress {
                    model_id,
                    downloaded_bytes,
                    total_bytes,
                } => {
                    if let Some(p) = self.active_downloads.get_mut(&model_id) {
                        p.downloaded_bytes = downloaded_bytes;
                        if total_bytes.is_some() {
                            p.total_bytes = total_bytes;
                        }
                    }
                }
                DownloadEvent::Decompressing { model_id } => {
                    if let Some(p) = self.active_downloads.get_mut(&model_id) {
                        p.decompressing = true;
                    }
                }
                DownloadEvent::Completed { model_id, .. } => {
                    self.active_downloads.remove(&model_id);
                    self.set_banner(format!("Downloaded and installed '{model_id}'"), false);
                }
                DownloadEvent::Failed { model_id, error } => {
                    self.active_downloads.remove(&model_id);
                    if !error.to_ascii_lowercase().contains("cancelled") {
                        self.set_banner(
                            format!("Download failed for '{model_id}': {error}"),
                            true,
                        );
                    }
                }
            }
        }

        // Auto-clear non-error banners after 4 seconds
        if let (Some((_, is_error)), Some(at)) = (&self.status_banner, self.status_banner_at) {
            if !*is_error && at.elapsed() >= Duration::from_secs(4) {
                self.status_banner = None;
                self.status_banner_at = None;
            }
        }
    }

    /// The window has no system title bar, so this one bar carries the name, the
    /// navigation, the recording state and the window controls.
    fn show_title_bar(&mut self, ctx: &egui::Context, p: &Palette) {
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        egui::TopBottomPanel::top("title_bar")
            .exact_height(44.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.desk))
            .show(ctx, |ui| {
                // Registered first so that tabs and buttons on top of it win the pointer.
                let bar = ui.interact(
                    ui.max_rect(),
                    ui.id().with("drag"),
                    Sense::click_and_drag(),
                );
                if bar.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                } else if bar.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add_space(18.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new("Vocalize").font(kit::serif(22.0)).color(p.ink),
                        )
                        .selectable(false),
                    );
                    ui.add_space(20.0);

                    let models_label = match self.active_downloads.len() {
                        0 => "Models".to_owned(),
                        n => format!("Models ({n} downloading)"),
                    };
                    for (section, label) in [
                        (NavSection::Playground, "Dictate"),
                        (NavSection::Models, models_label.as_str()),
                        (NavSection::Settings, "Settings"),
                    ] {
                        if kit::tab(ui, p, label, self.active_section == section).clicked() {
                            self.active_section = section;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let close_hint = if self.config.run_in_background {
                            "Close window, keep the shortcut working"
                        } else {
                            "Quit Vocalize"
                        };
                        if window_control(ui, p, WindowControl::Close, close_hint).clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        let (kind, hint) = if maximized {
                            (WindowControl::Restore, "Restore")
                        } else {
                            (WindowControl::Maximize, "Maximize")
                        };
                        if window_control(ui, p, kind, hint).clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                        }
                        if window_control(ui, p, WindowControl::Minimize, "Minimize").clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }
                        ui.add_space(12.0);
                        self.show_recording_state(ui, p);
                    });
                });
            });
    }

    fn show_recording_state(&self, ui: &mut Ui, p: &Palette) {
        let (label, color) = match (self.dictation_state, self.active_target) {
            (DictationState::Idle, _) => return,
            (DictationState::LoadingModel, _) => ("Loading voice model", p.ink_soft),
            (DictationState::Listening, DictationTarget::SystemWide) => {
                ("Recording for another app", p.red)
            }
            (DictationState::Listening, DictationTarget::Playground) => ("Recording", p.red),
            (DictationState::Finalizing, _) => ("Finishing the last words", p.ink_soft),
        };
        ui.add(
            egui::Label::new(RichText::new(label).font(kit::bold(kit::SMALL)).color(color))
                .selectable(false),
        );
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 5.0, color);
    }

    fn show_notice(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some((msg, is_error)) = self.status_banner.clone() else {
            return;
        };
        let mut dismiss = false;
        egui::TopBottomPanel::top("notice")
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(p.shade)
                    .inner_margin(Margin::symmetric(18, 6)),
            )
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    dismiss = kit::button(ui, p, kit::Tone::Plain, None, "Dismiss").clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let (icon, color) = if is_error {
                            (IconKind::Alert, p.red)
                        } else {
                            (IconKind::Check, p.ink)
                        };
                        draw_icon(ui, 16.0, icon, color);
                        ui.add(egui::Label::new(RichText::new(msg).color(color)).wrap());
                    });
                });
            });
        if dismiss {
            self.status_banner = None;
            self.status_banner_at = None;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowControl {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn window_control(ui: &mut Ui, p: &Palette, kind: WindowControl, hint: &str) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(46.0, ui.available_height()), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hint));
    let (fill, fg) = match (resp.hovered(), kind) {
        (true, WindowControl::Close) => (p.red_fill, Color32::WHITE),
        (true, _) => (p.shade, p.ink),
        _ => (Color32::TRANSPARENT, p.ink_soft),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, p.pen),
            StrokeKind::Inside,
        );
    }
    let stroke = Stroke::new(1.4_f32, fg);
    let glyph = Rect::from_center_size(rect.center(), Vec2::splat(11.0));
    match kind {
        WindowControl::Minimize => {
            painter.hline(glyph.x_range(), glyph.center().y, stroke);
        }
        WindowControl::Maximize => {
            painter.rect_stroke(glyph, CornerRadius::ZERO, stroke, StrokeKind::Middle);
        }
        WindowControl::Restore => {
            let front = Rect::from_min_max(glyph.min + Vec2::new(0.0, 3.0), glyph.max - Vec2::new(3.0, 0.0));
            painter.rect_stroke(front, CornerRadius::ZERO, stroke, StrokeKind::Middle);
            painter.add(Shape::line(
                vec![
                    glyph.min + Vec2::new(3.0, 0.0),
                    glyph.right_top(),
                    glyph.max - Vec2::new(0.0, 3.0),
                ],
                stroke,
            ));
        }
        WindowControl::Close => {
            painter.line_segment([glyph.left_top(), glyph.right_bottom()], stroke);
            painter.line_segment([glyph.right_top(), glyph.left_bottom()], stroke);
        }
    }
    resp.on_hover_text(hint)
}

/// Without a system frame the window edges have to start a resize themselves.
fn resize_from_edges(ctx: &egui::Context) {
    use egui::ResizeDirection as Dir;
    const GRIP: f32 = 5.0;

    let (maximized, pos, pressed) = ctx.input(|i| {
        (
            i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false),
            i.pointer.latest_pos(),
            i.pointer.primary_pressed(),
        )
    });
    let Some(pos) = pos.filter(|_| !maximized) else {
        return;
    };
    let r = ctx.screen_rect();
    let (w, e) = (pos.x < r.left() + GRIP, pos.x > r.right() - GRIP);
    let (n, s) = (pos.y < r.top() + GRIP, pos.y > r.bottom() - GRIP);
    let (dir, cursor) = match (n, s, w, e) {
        (true, _, true, _) => (Dir::NorthWest, CursorIcon::ResizeNorthWest),
        (true, _, _, true) => (Dir::NorthEast, CursorIcon::ResizeNorthEast),
        (_, true, true, _) => (Dir::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (Dir::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (Dir::North, CursorIcon::ResizeNorth),
        (_, true, ..) => (Dir::South, CursorIcon::ResizeSouth),
        (_, _, true, _) => (Dir::West, CursorIcon::ResizeWest),
        (_, _, _, true) => (Dir::East, CursorIcon::ResizeEast),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

impl eframe::App for VocalizeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Intercept window close when run_in_background is enabled so global shortcuts stay alive
        if ctx.input(|i| i.viewport().close_requested())
            && self.config.run_in_background
            && !self.force_quit
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }

        self.refresh_auto_theme_if_needed(ctx);
        self.poll_events();

        // Keep UI responsive while listening, downloading, or capturing a shortcut
        if self.dictation_state != DictationState::Idle
            || !self.active_downloads.is_empty()
            || self.shortcut_capture.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        let p = Palette::for_mode(self.dark_mode);
        self.show_title_bar(ctx, &p);
        self.show_notice(ctx, &p);

        // The dictation page runs to the window edge; the other screens keep a margin.
        let margin = if self.active_section == NavSection::Playground {
            Margin::ZERO
        } else {
            Margin::symmetric(32, 24)
        };
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.sheet).inner_margin(margin))
            .show(ctx, |ui| match self.active_section {
                NavSection::Playground => playground::show(self, ui, &p),
                NavSection::Models => models_view::show(self, ui, &p),
                NavSection::Settings => settings_view::show(self, ui, &p),
            });

        settings_view::show_shortcut_capture_modal(self, ctx, &p);

        // Outline that the missing system frame would have drawn.
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "window_edge".into()))
            .rect_stroke(
                ctx.screen_rect(),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, p.rule),
                StrokeKind::Inside,
            );
        // Last, so its cursor wins over the widgets below the edge.
        resize_from_edges(ctx);
    }
}
