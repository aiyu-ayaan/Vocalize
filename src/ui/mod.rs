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
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, ViewportCommand, Visuals,
};
use kit::Palette;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

// ============================================================================
// Design System Tokens (MASTER.md — Swiss Minimalism, 4/8px spacing, Inter)
// ============================================================================

pub(crate) const SPACE_XS: f32 = 4.0;
pub(crate) const SPACE_SM: f32 = 8.0;
pub(crate) const SPACE_MD: f32 = 16.0;
pub(crate) const SPACE_LG: f32 = 24.0;

pub(crate) const TYPE_XS: f32 = 12.0;
pub(crate) const TYPE_SM: f32 = 14.0;
pub(crate) const TYPE_BASE: f32 = 16.0;
pub(crate) const TYPE_LG: f32 = 18.0;
pub(crate) const TYPE_XL: f32 = 24.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ThemeTokens {
    pub primary: Color32,        // #DC2626 recording red
    pub primary_hover: Color32,  // #EF4444
    pub on_primary: Color32,     // #FFFFFF
    pub accent: Color32,         // #2563EB waveform blue CTA
    pub accent_hover: Color32,   // #1D4ED8
    pub on_accent: Color32,      // #FFFFFF
    pub bg: Color32,             // main canvas
    pub sidebar_bg: Color32,     // left nav rail
    pub card: Color32,           // surface card
    pub card_alt: Color32,       // subtle nested surface
    pub fg: Color32,             // primary text (>= 4.5:1)
    pub muted_fg: Color32,       // secondary text (>= 4.5:1)
    pub muted_bg: Color32,       // soft badge / callout bg
    pub recording_tint: Color32, // #FCF1F1 light / dark crimson tint
    pub border: Color32,         // crisp Swiss hairline
    pub accent_border: Color32,  // #FAE4E4 light / crimson dark
    pub success: Color32,
    pub success_bg: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub danger_bg: Color32,
}

impl ThemeTokens {
    pub fn light() -> Self {
        Self {
            primary: Color32::from_rgb(0xDC, 0x26, 0x26),
            primary_hover: Color32::from_rgb(0xEF, 0x44, 0x44),
            on_primary: Color32::WHITE,
            accent: Color32::from_rgb(0x25, 0x63, 0xEB),
            accent_hover: Color32::from_rgb(0x1D, 0x4E, 0xD8),
            on_accent: Color32::WHITE,
            bg: Color32::WHITE,
            sidebar_bg: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            card: Color32::WHITE,
            card_alt: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            fg: Color32::from_rgb(0x0F, 0x17, 0x2A),
            muted_fg: Color32::from_rgb(0x47, 0x55, 0x69),
            muted_bg: Color32::from_rgb(0xF1, 0xF5, 0xF9),
            recording_tint: Color32::from_rgb(0xFC, 0xF1, 0xF1),
            border: Color32::from_rgb(0xE2, 0xE8, 0xF0),
            accent_border: Color32::from_rgb(0xFA, 0xE4, 0xE4),
            success: Color32::from_rgb(0x15, 0x80, 0x3D),
            success_bg: Color32::from_rgb(0xEC, 0xFD, 0xF5),
            warning: Color32::from_rgb(0xB4, 0x53, 0x09),
            warning_bg: Color32::from_rgb(0xFF, 0xFB, 0xEB),
            danger_bg: Color32::from_rgb(0xFE, 0xF2, 0xF2),
        }
    }

    pub fn dark() -> Self {
        Self {
            primary: Color32::from_rgb(0xDC, 0x26, 0x26),
            primary_hover: Color32::from_rgb(0xEF, 0x44, 0x44),
            on_primary: Color32::WHITE,
            accent: Color32::from_rgb(0x25, 0x63, 0xEB),
            accent_hover: Color32::from_rgb(0x3B, 0x82, 0xF6),
            on_accent: Color32::WHITE,
            bg: Color32::from_rgb(0x0B, 0x11, 0x20),
            sidebar_bg: Color32::from_rgb(0x0F, 0x17, 0x2A),
            card: Color32::from_rgb(0x11, 0x18, 0x27),
            card_alt: Color32::from_rgb(0x1E, 0x29, 0x3B),
            fg: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            muted_fg: Color32::from_rgb(0x94, 0xA3, 0xB8),
            muted_bg: Color32::from_rgb(0x1E, 0x29, 0x3B),
            recording_tint: Color32::from_rgb(0x2C, 0x12, 0x15),
            border: Color32::from_rgb(0x1E, 0x29, 0x3B),
            accent_border: Color32::from_rgb(0x7F, 0x1D, 0x1D),
            success: Color32::from_rgb(0x4A, 0xDE, 0x80),
            success_bg: Color32::from_rgb(0x0F, 0x29, 0x1E),
            warning: Color32::from_rgb(0xFB, 0xBF, 0x24),
            warning_bg: Color32::from_rgb(0x2D, 0x21, 0x0A),
            danger_bg: Color32::from_rgb(0x2C, 0x12, 0x15),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

// ============================================================================
// Custom Vector Painter Icons (zero emojis!)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconKind {
    Mic,
    Stop,
    Waveform,
    Models,
    Settings,
    Download,
    Trash,
    Check,
    Copy,
    Sun,
    Moon,
    Refresh,
    Alert,
    Search,
    Close,
    Keyboard,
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
        IconKind::Waveform => {
            let heights = [0.28, 0.62, 0.90, 0.52, 0.34];
            let spacing = s * 0.18;
            let start_x = c.x - spacing * 2.0;
            let bar_stroke = Stroke::new((s * 0.12).clamp(1.6, 2.6), color);
            for (i, h) in heights.iter().enumerate() {
                let x = start_x + i as f32 * spacing;
                let half = s * 0.44 * h;
                painter.line_segment(
                    [Pos2::new(x, c.y - half), Pos2::new(x, c.y + half)],
                    bar_stroke,
                );
            }
        }
        IconKind::Models => {
            // Isometric cube
            let r = s * 0.40;
            let top = Pos2::new(c.x, c.y - r);
            let bot = Pos2::new(c.x, c.y + r);
            let dx = r * 0.866;
            let dy = r * 0.5;
            let tl = Pos2::new(c.x - dx, c.y - dy);
            let tr = Pos2::new(c.x + dx, c.y - dy);
            let bl = Pos2::new(c.x - dx, c.y + dy);
            let br = Pos2::new(c.x + dx, c.y + dy);
            painter.add(Shape::closed_line(vec![top, tr, br, bot, bl, tl], stroke));
            painter.line_segment([tl, c], stroke);
            painter.line_segment([tr, c], stroke);
            painter.line_segment([c, bot], stroke);
        }
        IconKind::Settings => {
            // Gear: inner circle + outer ring + 8 radial teeth
            painter.circle_stroke(c, s * 0.16, stroke);
            painter.circle_stroke(c, s * 0.30, stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = Pos2::new(c.x + a.cos() * s * 0.30, c.y + a.sin() * s * 0.30);
                let p2 = Pos2::new(c.x + a.cos() * s * 0.43, c.y + a.sin() * s * 0.43);
                painter.line_segment([p1, p2], stroke);
            }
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
        IconKind::Sun => {
            painter.circle_stroke(c, s * 0.18, stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = Pos2::new(c.x + a.cos() * s * 0.29, c.y + a.sin() * s * 0.29);
                let p2 = Pos2::new(c.x + a.cos() * s * 0.42, c.y + a.sin() * s * 0.42);
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::Moon => {
            // Crescent moon using two arcs
            let r = s * 0.34;
            let mut pts = Vec::with_capacity(17);
            for i in 0..=16 {
                let a = -0.35 * std::f32::consts::PI
                    + (1.45 * std::f32::consts::PI) * (i as f32 / 16.0);
                pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            let inner_c = Pos2::new(c.x + s * 0.14, c.y - s * 0.10);
            let inner_r = s * 0.26;
            for i in (0..=12).rev() {
                let a = 0.20 * std::f32::consts::PI
                    + (0.95 * std::f32::consts::PI) * (i as f32 / 12.0);
                pts.push(Pos2::new(
                    inner_c.x + inner_r * a.cos(),
                    inner_c.y + inner_r * a.sin(),
                ));
            }
            painter.add(Shape::closed_line(pts, stroke));
        }
        IconKind::Refresh => {
            let r = s * 0.32;
            let mut pts = Vec::with_capacity(15);
            for i in 0..=14 {
                let a = -0.15 * std::f32::consts::PI
                    + (1.60 * std::f32::consts::PI) * (i as f32 / 14.0);
                pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            painter.add(Shape::line(pts, stroke));
            // Arrowhead at top-right
            let tip = Pos2::new(c.x + r * 0.89, c.y - r * 0.45);
            painter.add(Shape::line(
                vec![
                    Pos2::new(tip.x - s * 0.18, tip.y - s * 0.04),
                    tip,
                    Pos2::new(tip.x + s * 0.04, tip.y - s * 0.18),
                ],
                stroke,
            ));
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
        IconKind::Search => {
            let lc = Pos2::new(c.x - s * 0.08, c.y - s * 0.08);
            painter.circle_stroke(lc, s * 0.26, stroke);
            painter.line_segment(
                [
                    Pos2::new(lc.x + s * 0.18, lc.y + s * 0.18),
                    Pos2::new(c.x + s * 0.38, c.y + s * 0.38),
                ],
                stroke,
            );
        }
        IconKind::Close => {
            let d = s * 0.28;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
        }
        IconKind::Keyboard => {
            let body = Rect::from_center_size(c, Vec2::new(s * 0.88, s * 0.58));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Middle);
            let dot_r = (s * 0.045).max(1.0);
            for row in [-0.10_f32, 0.03_f32] {
                for col in [-0.26_f32, -0.09, 0.09, 0.26] {
                    painter.circle_filled(
                        Pos2::new(c.x + s * col, c.y + s * row),
                        dot_r,
                        color,
                    );
                }
            }
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.20, c.y + s * 0.16),
                    Pos2::new(c.x + s * 0.20, c.y + s * 0.16),
                ],
                stroke,
            );
        }
    }
}

pub(crate) fn draw_icon(ui: &mut Ui, size: f32, kind: IconKind, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, kind, color);
}

// ============================================================================
// Reusable Swiss Components
// ============================================================================

pub(crate) fn card_frame(t: &ThemeTokens) -> Frame {
    Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0_f32, t.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(SPACE_MD as i8))
}

pub(crate) fn pill_badge(
    ui: &mut Ui,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Option<Color32>,
) {
    let stroke = border
        .map(|c| Stroke::new(1.0_f32, c))
        .unwrap_or(Stroke::NONE);
    Frame::new()
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(TYPE_XS)
                    .strong()
                    .color(fg),
            );
        });
}

pub(crate) fn section_header(ui: &mut Ui, t: &ThemeTokens, title: &str, subtitle: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = SPACE_XS;
        ui.label(RichText::new(title).size(TYPE_XL).strong().color(t.fg));
        ui.label(RichText::new(subtitle).size(TYPE_SM).color(t.muted_fg));
    });
}

pub(crate) fn styled_action_button(
    ui: &mut Ui,
    icon: Option<IconKind>,
    label: &str,
    bg: Color32,
    bg_hover: Color32,
    fg: Color32,
    border: Option<Color32>,
    height: f32,
) -> Response {
    let font = FontId::proportional(TYPE_SM);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let icon_space = if icon.is_some() { 16.0 + 8.0 } else { 0.0 };
    let width = galley.size().x + icon_space + 28.0;

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        bg_hover
    } else {
        bg
    };
    let stroke = border
        .map(|c| Stroke::new(1.0_f32, c))
        .unwrap_or(Stroke::NONE);

    ui.painter()
        .rect(rect, CornerRadius::same(8), fill, stroke, StrokeKind::Inside);

    let content_w = galley.size().x + icon_space;
    let start_x = rect.center().x - content_w * 0.5;
    let cy = rect.center().y;

    let text_x = if let Some(kind) = icon {
        let icon_rect = Rect::from_center_size(Pos2::new(start_x + 8.0, cy), Vec2::splat(15.0));
        paint_icon(ui.painter(), icon_rect, kind, fg);
        start_x + 16.0 + 8.0
    } else {
        start_x
    };

    ui.painter().galley(
        Pos2::new(text_x, cy - galley.size().y * 0.5),
        galley,
        fg,
    );
    response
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

    pub(crate) fn sync_hotkey_config(&self) {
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
        self.sync_hotkey_config();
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

        let t = ThemeTokens::for_mode(self.dark_mode);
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
                NavSection::Models => models_view::show(self, ui, &t),
                NavSection::Settings => settings_view::show(self, ui, &t),
            });

        settings_view::show_shortcut_capture_modal(self, ctx, &t);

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
