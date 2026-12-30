mod models_view;
mod playground;
mod settings_view;

use crate::asr::{DictationConfig, DictationHandle};
use crate::audio::{self, AudioDevice};
use crate::config::{AppConfig, AppPaths};
use crate::hotkey::HotkeyListener;
use crate::injector::{self, TextInjector};
use crate::models::{self, ModelManager};
use crate::types::{
    DictationState, DictationTarget, DownloadEvent, HotkeyEvent, HotkeyMode, ModelInfo, ModelKind,
    NavSection, ShortcutConfig, SystemDiagnostics, TranscriptEvent,
};
use crossbeam_channel::{Receiver, Sender};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, Visuals,
};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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

pub(crate) fn apply_egui_visuals(ctx: &egui::Context, dark: bool) {
    let t = ThemeTokens::for_mode(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.override_text_color = Some(t.fg);
    visuals.panel_fill = t.bg;
    visuals.window_fill = t.card;
    visuals.extreme_bg_color = t.card_alt;
    visuals.faint_bg_color = t.muted_bg;
    visuals.selection.bg_fill = t.accent;
    visuals.selection.stroke = Stroke::new(1.5_f32, t.on_accent);

    visuals.widgets.noninteractive.bg_fill = t.card;
    visuals.widgets.noninteractive.weak_bg_fill = t.muted_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.fg);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = t.card_alt;
    visuals.widgets.inactive.weak_bg_fill = t.muted_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.2_f32, t.fg);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = t.muted_bg;
    visuals.widgets.hovered.weak_bg_fill = t.muted_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, t.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, t.fg);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = t.accent;
    visuals.widgets.active.weak_bg_fill = t.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, t.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, t.on_accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(SPACE_SM, SPACE_SM);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size = Vec2::new(36.0, 32.0);
    style.interaction.selectable_labels = true;
    ctx.set_style(style);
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

pub struct VocalizeApp {
    pub(crate) paths: AppPaths,
    pub(crate) config: AppConfig,
    pub(crate) dark_mode: bool,
    pub(crate) active_section: NavSection,

    // Models & Downloads
    pub(crate) model_manager: ModelManager,
    pub(crate) catalog: Vec<ModelInfo>,
    pub(crate) model_search: String,
    pub(crate) model_filter: ModelFilter,
    pub(crate) active_downloads: HashMap<String, DownloadProgress>,
    download_tx: Sender<DownloadEvent>,
    download_rx: Receiver<DownloadEvent>,

    // Dictation & Transcript
    pub(crate) dictation_state: DictationState,
    pub(crate) dictation_target: DictationTarget,
    pub(crate) active_target: DictationTarget,
    dictation_handle: Option<DictationHandle>,
    transcript_tx: Sender<TranscriptEvent>,
    transcript_rx: Receiver<TranscriptEvent>,
    pub(crate) committed_transcript: String,
    pub(crate) interim_transcript: String,
    pub(crate) detected_language: Option<String>,
    pub(crate) audio_level: f32,
    pub(crate) level_history: VecDeque<f32>,

    // Global Hotkey & System Injection
    hotkey_shortcut: Arc<Mutex<ShortcutConfig>>,
    hotkey_enabled: Arc<AtomicBool>,
    hotkey_rx: Receiver<HotkeyEvent>,
    _hotkey_listener: Option<HotkeyListener>,
    pub(crate) hotkey_warning: Option<String>,
    text_injector: TextInjector,

    // Hardware & Diagnostics
    pub(crate) input_devices: Vec<AudioDevice>,
    pub(crate) diagnostics: SystemDiagnostics,

    // Transient UI feedback banner
    pub(crate) status_banner: Option<(String, bool)>,
    status_banner_at: Option<Instant>,
}

impl VocalizeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: AppPaths, config: AppConfig) -> Self {
        let dark_mode = false;
        apply_egui_visuals(&cc.egui_ctx, dark_mode);

        let model_manager = ModelManager::new(paths.models_dir.clone());
        let catalog = models::catalog();

        let (download_tx, download_rx) = crossbeam_channel::unbounded();
        let (transcript_tx, transcript_rx) = crossbeam_channel::unbounded();
        let (hotkey_tx, hotkey_rx) = crossbeam_channel::unbounded();

        let hotkey_shortcut = Arc::new(Mutex::new(config.shortcut.clone()));
        let hotkey_enabled = Arc::new(AtomicBool::new(config.global_shortcut_enabled));

        let (_hotkey_listener, hotkey_warning) = match HotkeyListener::start(
            Arc::clone(&hotkey_shortcut),
            Arc::clone(&hotkey_enabled),
            hotkey_tx,
        ) {
            Ok(listener) => (Some(listener), None),
            Err(err) => {
                tracing::warn!("global hotkey listener unavailable: {err:#}");
                (None, Some(err.to_string()))
            }
        };

        let input_devices = audio::list_input_devices();
        let diagnostics = injector::gather_diagnostics(audio::detect_audio_backend());

        let mut level_history = VecDeque::with_capacity(48);
        level_history.resize(48, 0.0);

        Self {
            paths,
            config,
            dark_mode,
            active_section: NavSection::Playground,
            model_manager,
            catalog,
            model_search: String::new(),
            model_filter: ModelFilter::All,
            active_downloads: HashMap::new(),
            download_tx,
            download_rx,
            dictation_state: DictationState::Idle,
            dictation_target: DictationTarget::Playground,
            active_target: DictationTarget::Playground,
            dictation_handle: None,
            transcript_tx,
            transcript_rx,
            committed_transcript: String::new(),
            interim_transcript: String::new(),
            detected_language: None,
            audio_level: 0.0,
            level_history,
            hotkey_shortcut,
            hotkey_enabled,
            hotkey_rx,
            _hotkey_listener,
            hotkey_warning,
            text_injector: TextInjector::new(),
            input_devices,
            diagnostics,
            status_banner: None,
            status_banner_at: None,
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
    }

    pub(crate) fn sync_hotkey_config(&self) {
        if let Ok(mut guard) = self.hotkey_shortcut.lock() {
            *guard = self.config.shortcut.clone();
        }
        self.hotkey_enabled
            .store(self.config.global_shortcut_enabled, Ordering::Relaxed);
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

        // Automatically ensure Silero VAD is downloaded alongside any ASR pack
        if info.kind == ModelKind::AsrPack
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
        let Some(model_info) = self.active_model_info().cloned() else {
            self.set_banner(
                format!(
                    "Active model '{}' not found in catalog.",
                    self.config.active_model_id
                ),
                true,
            );
            return;
        };

        if !self.model_manager.is_installed(&model_info) {
            self.set_banner(
                format!(
                    "Model '{}' is not downloaded yet. Download it from the Models tab.",
                    model_info.id
                ),
                true,
            );
            return;
        }
        if !self.model_manager.is_vad_installed() {
            self.set_banner(
                "Silero VAD is required for dictation. Download it from the Models tab.",
                true,
            );
            return;
        }

        let lid_path = if self.is_tinylid_installed() {
            Some(self.model_manager.lid_path())
        } else {
            None
        };

        let cfg = DictationConfig {
            asr_path: self.model_manager.model_path(&model_info),
            vad_path: self.model_manager.vad_path(),
            lid_path,
            language: self.config.language.clone(),
            auto_detect: self.config.auto_detect_language,
            threads: self.config.threads,
            beam_width: self.config.beam_width,
            input_device: self.config.input_device.clone(),
        };

        self.active_target = target;
        self.interim_transcript.clear();
        self.detected_language = None;

        match DictationHandle::start(cfg, self.transcript_tx.clone()) {
            Ok(handle) => {
                self.dictation_handle = Some(handle);
                self.dictation_state = DictationState::LoadingModel;
            }
            Err(err) => {
                self.set_banner(format!("Failed to start dictation: {err:#}"), true);
            }
        }
    }

    pub(crate) fn stop_dictation(&mut self) {
        if let Some(ref handle) = self.dictation_handle {
            handle.stop();
        }
    }

    fn poll_events(&mut self) {
        // 1. Global hotkey events
        while let Ok(ev) = self.hotkey_rx.try_recv() {
            if !self.config.global_shortcut_enabled {
                continue;
            }
            match (self.config.hotkey_mode, ev) {
                (HotkeyMode::Toggle, HotkeyEvent::Pressed) => {
                    if self.dictation_state == DictationState::Idle {
                        self.start_dictation(DictationTarget::SystemWide);
                    } else {
                        self.stop_dictation();
                    }
                }
                (HotkeyMode::PushToTalk, HotkeyEvent::Pressed) => {
                    if self.dictation_state == DictationState::Idle {
                        self.start_dictation(DictationTarget::SystemWide);
                    }
                }
                (HotkeyMode::PushToTalk, HotkeyEvent::Released) => {
                    if self.dictation_state != DictationState::Idle {
                        self.stop_dictation();
                    }
                }
                (HotkeyMode::Toggle, HotkeyEvent::Released) => {}
            }
        }

        // 2. ASR transcript & audio level events
        while let Ok(ev) = self.transcript_rx.try_recv() {
            match ev {
                TranscriptEvent::Interim(text) => {
                    self.interim_transcript = text;
                }
                TranscriptEvent::Commit(text) => {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        if !self.committed_transcript.is_empty()
                            && !self.committed_transcript.ends_with(char::is_whitespace)
                        {
                            self.committed_transcript.push(' ');
                        }
                        self.committed_transcript.push_str(trimmed);
                    }
                    self.interim_transcript.clear();

                    if self.active_target == DictationTarget::SystemWide && !trimmed.is_empty() {
                        let to_inject = if self.config.trailing_space {
                            format!("{trimmed} ")
                        } else {
                            trimmed.to_string()
                        };
                        if let Err(err) = self
                            .text_injector
                            .inject_text(&to_inject, self.config.injection_mode)
                        {
                            tracing::warn!("text injection failed: {err:#}");
                            self.set_banner(format!("Text injection failed: {err}"), true);
                        }
                    }
                }
                TranscriptEvent::AudioLevel(level) => {
                    // Boost quiet mic RMS gently for responsive visual feedback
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
                        self.dictation_handle = None;
                        self.audio_level = 0.0;
                    }
                }
                TranscriptEvent::Error(msg) => {
                    self.set_banner(msg, true);
                }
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

    fn show_sidebar(&mut self, ctx: &egui::Context, t: &ThemeTokens) {
        egui::SidePanel::left("vocalize_sidebar")
            .resizable(false)
            .exact_width(224.0)
            .frame(
                Frame::new()
                    .fill(t.sidebar_bg)
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .inner_margin(Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| {
                // Brand mark
                ui.horizontal(|ui| {
                    let (mark_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    ui.painter().rect_filled(
                        mark_rect,
                        CornerRadius::same(8),
                        t.primary,
                    );
                    paint_icon(
                        ui.painter(),
                        mark_rect.shrink(6.0),
                        IconKind::Waveform,
                        t.on_primary,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new("Vocalize").size(TYPE_LG).strong().color(t.fg));
                        ui.label(
                            RichText::new("On-device TinyASR")
                                .size(TYPE_XS)
                                .color(t.muted_fg),
                        );
                    });
                });

                ui.add_space(SPACE_LG);

                // Navigation buttons
                let nav_items = [
                    (NavSection::Playground, IconKind::Mic, "Playground"),
                    (NavSection::Models, IconKind::Models, "Models"),
                    (NavSection::Settings, IconKind::Settings, "Settings"),
                ];

                for (section, icon, label) in nav_items {
                    let active = self.active_section == section;
                    let width = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

                    let bg = if active {
                        if self.dark_mode {
                            Color32::from_rgb(0x1E, 0x29, 0x3B)
                        } else {
                            Color32::WHITE
                        }
                    } else if resp.hovered() {
                        t.muted_bg
                    } else {
                        Color32::TRANSPARENT
                    };

                    let stroke = if active {
                        Stroke::new(1.0_f32, t.border)
                    } else {
                        Stroke::NONE
                    };

                    ui.painter().rect(
                        rect,
                        CornerRadius::same(8),
                        bg,
                        stroke,
                        StrokeKind::Inside,
                    );

                    // Left Swiss active accent bar
                    if active {
                        let bar = Rect::from_min_max(
                            Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                            Pos2::new(rect.left() + 5.0, rect.bottom() - 8.0),
                        );
                        ui.painter()
                            .rect_filled(bar, CornerRadius::same(2), t.accent);
                    }

                    let content_color = if active { t.fg } else { t.muted_fg };
                    let icon_color = if active { t.accent } else { t.muted_fg };

                    let icon_rect = Rect::from_center_size(
                        Pos2::new(rect.left() + 24.0, rect.center().y),
                        Vec2::splat(16.0),
                    );
                    paint_icon(ui.painter(), icon_rect, icon, icon_color);

                    ui.painter().text(
                        Pos2::new(rect.left() + 44.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(TYPE_SM),
                        content_color,
                    );

                    // Active download badge on Models item
                    if section == NavSection::Models && !self.active_downloads.is_empty() {
                        let badge_rect = Rect::from_center_size(
                            Pos2::new(rect.right() - 18.0, rect.center().y),
                            Vec2::new(20.0, 18.0),
                        );
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(9),
                            t.accent,
                        );
                        ui.painter().text(
                            badge_rect.center(),
                            Align2::CENTER_CENTER,
                            self.active_downloads.len().to_string(),
                            FontId::proportional(11.0),
                            t.on_accent,
                        );
                    }

                    if resp.clicked() {
                        self.active_section = section;
                    }
                    ui.add_space(SPACE_XS);
                }

                // Bottom footer: status pill + theme switcher
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_SM;

                    // Theme toggle button
                    let theme_label = if self.dark_mode {
                        "Light Mode"
                    } else {
                        "Dark Mode"
                    };
                    let theme_icon = if self.dark_mode {
                        IconKind::Sun
                    } else {
                        IconKind::Moon
                    };
                    if styled_action_button(
                        ui,
                        Some(theme_icon),
                        theme_label,
                        t.card,
                        t.muted_bg,
                        t.fg,
                        Some(t.border),
                        34.0,
                    )
                    .clicked()
                    {
                        self.dark_mode = !self.dark_mode;
                        apply_egui_visuals(ctx, self.dark_mode);
                    }

                    // Live engine status card
                    Frame::new()
                        .fill(t.card)
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let (status_label, dot_color) = match self.dictation_state {
                                DictationState::Idle => ("Ready", t.success),
                                DictationState::LoadingModel => ("Loading model...", t.warning),
                                DictationState::Listening => ("Listening", t.primary),
                                DictationState::Finalizing => ("Finalizing...", t.accent),
                            };

                            ui.horizontal(|ui| {
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                if self.dictation_state == DictationState::Listening {
                                    let pulse =
                                        ((ctx.input(|i| i.time) * 4.0).sin() as f32 * 0.5 + 0.5)
                                            .clamp(0.0, 1.0);
                                    ui.painter().circle_filled(
                                        dot_rect.center(),
                                        3.5 + pulse * 2.5,
                                        Color32::from_rgba_unmultiplied(0xDC, 0x26, 0x26, 75),
                                    );
                                }
                                ui.painter().circle_filled(dot_rect.center(), 3.8, dot_color);
                                ui.label(
                                    RichText::new(status_label)
                                        .size(TYPE_XS)
                                        .strong()
                                        .color(t.fg),
                                );
                            });

                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(self.config.shortcut.display_label())
                                    .size(TYPE_XS)
                                    .monospace()
                                    .color(t.muted_fg),
                            );
                        });
                });
            });
    }
}

impl eframe::App for VocalizeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();

        // Keep polling at ~30 FPS whenever listening, downloading, or hotkey listener is active
        // so global hotkeys work even when another app (e.g. Chrome) has focus.
        if self.dictation_state != DictationState::Idle
            || !self.active_downloads.is_empty()
            || self._hotkey_listener.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        let t = ThemeTokens::for_mode(self.dark_mode);
        self.show_sidebar(ctx, &t);

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(t.bg)
                    .inner_margin(Margin::symmetric(SPACE_LG as i8, SPACE_LG as i8)),
            )
            .show(ctx, |ui| {
                // Transient status banner
                if let Some((msg, is_error)) = self.status_banner.clone() {
                    let (bg, fg, border) = if is_error {
                        (t.danger_bg, t.primary, t.accent_border)
                    } else {
                        (t.success_bg, t.success, t.border)
                    };
                    let mut dismiss = false;
                    Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                draw_icon(
                                    ui,
                                    15.0,
                                    if is_error {
                                        IconKind::Alert
                                    } else {
                                        IconKind::Check
                                    },
                                    fg,
                                );
                                ui.label(RichText::new(&msg).size(TYPE_SM).color(fg));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::splat(20.0),
                                        Sense::click(),
                                    );
                                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                    paint_icon(
                                        ui.painter(),
                                        rect.shrink(3.0),
                                        IconKind::Close,
                                        fg,
                                    );
                                    if resp.clicked() {
                                        dismiss = true;
                                    }
                                });
                            });
                        });
                    if dismiss {
                        self.status_banner = None;
                        self.status_banner_at = None;
                    }
                    ui.add_space(SPACE_MD);
                }

                match self.active_section {
                    NavSection::Playground => playground::show(self, ui, &t),
                    NavSection::Models => models_view::show(self, ui, &t),
                    NavSection::Settings => settings_view::show(self, ui, &t),
                }
            });
    }
}
