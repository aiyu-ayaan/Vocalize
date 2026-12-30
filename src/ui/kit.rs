//! Shared look of the interface: one frame of chrome (title bar and sidebar) around a
//! lighter page, as in desktop chat apps.
//!
//! Colour carries meaning. Blue marks the main action, the keyboard focus and words that
//! may still change. Red means the microphone is recording, or an error.

use egui::{
    Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    Visuals, WidgetInfo, WidgetType,
};
use std::sync::Arc;

pub(crate) const SMALL: f32 = 13.5;
pub(crate) const BODY: f32 = 15.0;
pub(crate) const HEADING: f32 = 17.0;
pub(crate) const TITLE: f32 = 24.0;

const CONTROL_HEIGHT: f32 = 36.0;
const RADIUS: CornerRadius = CornerRadius::same(8);
pub(crate) const CARD_RADIUS: CornerRadius = CornerRadius::same(12);

#[derive(Debug, Clone, Copy)]
pub(crate) struct Palette {
    /// Title bar and sidebar.
    pub chrome: Color32,
    /// The page beside the sidebar.
    pub page: Color32,
    /// Groups that sit on the page.
    pub card: Color32,
    /// Hovered or selected areas, and quiet buttons.
    pub raised: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub soft: Color32,
    /// Blue as text or line.
    pub accent: Color32,
    /// Blue as a filled area under white text.
    pub accent_fill: Color32,
    /// Selected text.
    pub accent_wash: Color32,
    /// Recording and errors, as text or line.
    pub red: Color32,
    /// Red as a filled area under white text.
    pub red_fill: Color32,
    pub warn: Color32,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        let c = Color32::from_rgb;
        if dark {
            Self {
                chrome: c(0x1A, 0x1C, 0x21),
                page: c(0x24, 0x26, 0x2C),
                card: c(0x2D, 0x30, 0x37),
                raised: c(0x3A, 0x3E, 0x47),
                line: c(0x40, 0x44, 0x4E),
                ink: c(0xF2, 0xF3, 0xF5),
                soft: c(0xB9, 0xBE, 0xC9),
                accent: c(0x8C, 0xBA, 0xFF),
                accent_fill: c(0x24, 0x6B, 0xDB),
                accent_wash: c(0x2F, 0x4F, 0x86),
                red: c(0xFF, 0x9A, 0x96),
                red_fill: c(0xD1, 0x2F, 0x3B),
                warn: c(0xF5, 0xC4, 0x6B),
            }
        } else {
            Self {
                chrome: c(0xE6, 0xE9, 0xEE),
                page: c(0xFF, 0xFF, 0xFF),
                card: c(0xF4, 0xF5, 0xF8),
                raised: c(0xDC, 0xE0, 0xE8),
                line: c(0xD5, 0xD9, 0xE1),
                ink: c(0x1C, 0x1E, 0x24),
                soft: c(0x4E, 0x54, 0x61),
                accent: c(0x17, 0x54, 0xB8),
                accent_fill: c(0x24, 0x6B, 0xDB),
                accent_wash: c(0xC6, 0xDB, 0xFB),
                red: c(0xA9, 0x1B, 0x28),
                red_fill: c(0xCC, 0x2B, 0x37),
                warn: c(0x75, 0x46, 0x00),
            }
        }
    }
}

/// Glyphs of the bundled Phosphor icon font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    Mic = 0xe326,
    Stop = 0xe46c,
    Models = 0xe466,
    Settings = 0xe272,
    Download = 0xe20c,
    Trash = 0xe4a6,
    Check = 0xe184,
    Alert = 0xe4e0,
    Copy = 0xe1ca,
    Close = 0xe4f6,
    Search = 0xe30c,
    Power = 0xe3da,
    Desktop = 0xe560,
    Sun = 0xe472,
    Moon = 0xe330,
    CaretDown = 0xe136,
}

pub(crate) fn paint_icon(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32) {
    let glyph = char::from_u32(icon as u32).expect("icon code points are valid");
    let font = FontId::new(size, FontFamily::Name("icons".into()));
    let galley = painter.layout_no_wrap(glyph.to_string(), font, color);
    // Centred by its ink: the font's line height is taller than the drawing.
    let at = center - galley.mesh_bounds.center().to_vec2();
    painter.galley(at, galley, color);
}

pub(crate) fn icon(ui: &mut Ui, size: f32, icon: Icon, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect.center(), size, icon, color);
}

/// Paints Vocalize's 15-degree Kinetic Wave brand mark centred at `center` within `size`.
pub(crate) fn paint_brand_mark(painter: &Painter, center: Pos2, size: f32, p: &Palette) {
    let scale = size / 256.0;
    let angle = 15.0_f32.to_radians();
    let (sin_a, cos_a) = angle.sin_cos();

    // Matches assets/icons/vocalize-symbol.svg (cx, cy, length, radius, highlight)
    let bars: [(f32, f32, f32, f32, bool); 4] = [
        (48.0, 140.0, 62.0, 18.0, false),
        (101.0, 124.0, 162.0, 19.0, true),
        (155.0, 134.0, 114.0, 18.5, true),
        (208.0, 122.0, 48.0, 18.0, false),
    ];

    for (cx, cy, len, radius, bright) in bars {
        let mid = Pos2::new(
            center.x + (cx - 128.0) * scale,
            center.y + (cy - 128.0) * scale,
        );
        let half = len * 0.5 * scale;
        let dx = sin_a * half;
        let dy = -cos_a * half;
        let a = Pos2::new(mid.x - dx, mid.y - dy);
        let b = Pos2::new(mid.x + dx, mid.y + dy);
        let r = (radius * scale).max(1.0);
        let color = if bright { p.accent } else { p.accent_fill };
        painter.line_segment([a, b], Stroke::new(r * 2.0, color));
        painter.circle_filled(a, r, color);
        painter.circle_filled(b, r, color);
    }
}

pub(crate) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub(crate) fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let builtin = fonts.families[&FontFamily::Proportional].clone();
    for (name, family, bytes) in [
        (
            "inter",
            FontFamily::Proportional,
            include_bytes!("../../assets/fonts/Inter-Medium.ttf").as_slice(),
        ),
        (
            "inter-bold",
            FontFamily::Name("bold".into()),
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf").as_slice(),
        ),
        (
            "phosphor",
            FontFamily::Name("icons".into()),
            include_bytes!("../../assets/fonts/Phosphor-Fill.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut chain = vec![name.to_owned()];
        chain.extend(builtin.iter().cloned());
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

pub(crate) fn apply_visuals(ctx: &egui::Context, dark: bool) {
    let p = Palette::for_mode(dark);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };

    v.panel_fill = p.page;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CARD_RADIUS;
    v.menu_corner_radius = RADIUS;
    v.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 45 }),
    };
    v.window_shadow = v.popup_shadow;
    v.extreme_bg_color = p.card;
    v.faint_bg_color = p.raised;
    v.selection.bg_fill = p.accent_wash;
    v.selection.stroke = Stroke::new(1.0_f32, p.ink);
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.red;

    let w = &mut v.widgets;
    for (state, fill, outline) in [
        (&mut w.noninteractive, p.card, p.line),
        (&mut w.inactive, p.card, p.line),
        (&mut w.hovered, p.raised, p.soft),
        (&mut w.active, p.raised, p.accent),
        (&mut w.open, p.raised, p.soft),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, outline);
        state.fg_stroke = Stroke::new(1.2_f32, p.ink);
        state.corner_radius = RADIUS;
        state.expansion = 0.0;
    }
    // Slider rails and checkboxes need more contrast than a card-coloured fill gives.
    w.inactive.bg_fill = p.raised;
    w.inactive.bg_stroke.color = p.soft.gamma_multiply(0.55);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(10.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size = Vec2::new(36.0, CONTROL_HEIGHT);
        s.spacing.icon_width = 20.0;
        s.spacing.icon_width_inner = 12.0;
        s.spacing.icon_spacing = 6.0;
        s.spacing.menu_margin = Margin::same(6);
        for (style, font) in s.text_styles.iter_mut() {
            font.size = match style {
                egui::TextStyle::Small => SMALL,
                egui::TextStyle::Heading => HEADING,
                _ => BODY,
            };
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// The one main action of a place.
    Primary,
    /// Stops a running recording.
    Red,
    /// Everything else.
    Plain,
    /// Removes something.
    Danger,
}

fn focus_ring(ui: &Ui, resp: &Response, p: &Palette) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect.expand(2.0),
            CornerRadius::same(10),
            Stroke::new(2.0_f32, p.accent),
            StrokeKind::Outside,
        );
    }
}

/// Moves a fill towards the text colour while hovered, and further while pressed.
fn hover_fill(ui: &Ui, resp: &Response, fill: Color32, p: &Palette) -> Color32 {
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let press = if resp.is_pointer_button_down_on() { 0.08 } else { 0.0 };
    fill.lerp_to_gamma(p.ink, t * 0.09 + press)
}

pub(crate) fn button(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    button_sized(ui, p, tone, icon, label, CONTROL_HEIGHT)
}

pub(crate) fn button_sized(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    icon: Option<Icon>,
    label: &str,
    height: f32,
) -> Response {
    let (fill, fg) = match tone {
        Tone::Primary => (p.accent_fill, Color32::WHITE),
        Tone::Red => (p.red_fill, Color32::WHITE),
        Tone::Plain => (p.raised, p.ink),
        Tone::Danger => (p.raised, p.red),
    };
    let large = height > CONTROL_HEIGHT;
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold(BODY), fg);
    let icon_size = if large { 21.0 } else { 17.0 };
    let icon_w = if icon.is_some() { icon_size + 8.0 } else { 0.0 };
    let pad = if large { 20.0 } else { 14.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(galley.size().x + icon_w + pad * 2.0, height),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

    let radius = if large { CARD_RADIUS } else { RADIUS };
    let fill = hover_fill(ui, &resp, fill, p);
    ui.painter().rect_filled(rect, radius, fill);
    if let Some(kind) = icon {
        let at = Pos2::new(rect.left() + pad + icon_size * 0.5, rect.center().y);
        paint_icon(ui.painter(), at, icon_size, kind, fg);
    }
    ui.painter().galley(
        Pos2::new(
            rect.left() + pad + icon_w,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    focus_ring(ui, &resp, p);
    resp
}

/// Button that shows only an icon; `label` is its tooltip and accessible name.
pub(crate) fn icon_button(ui: &mut Ui, p: &Palette, kind: Icon, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(CONTROL_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, RADIUS, p.raised);
    }
    let fg = if resp.hovered() { p.ink } else { p.soft };
    paint_icon(ui.painter(), rect.center(), 19.0, kind, fg);
    focus_ring(ui, &resp, p);
    resp.on_hover_text(label)
}

/// One line of the sidebar: icon, name and an optional count at its right end.
pub(crate) fn nav_item(
    ui: &mut Ui,
    p: &Palette,
    kind: Icon,
    label: &str,
    count: Option<usize>,
    active: bool,
) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, label));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let lit = active || resp.hovered();
    if lit {
        let fill = if active { p.raised } else { p.raised.gamma_multiply(0.55) };
        ui.painter().rect_filled(rect, RADIUS, fill);
    }
    let fg = if lit { p.ink } else { p.soft };
    paint_icon(
        ui.painter(),
        Pos2::new(rect.left() + 22.0, rect.center().y),
        20.0,
        kind,
        if active { p.accent } else { fg },
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold(BODY), fg);
    let at = Pos2::new(rect.left() + 42.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(at, galley, fg);
    if let Some(count) = count {
        let galley = ui
            .painter()
            .layout_no_wrap(count.to_string(), bold(12.5), Color32::WHITE);
        let pill = Rect::from_center_size(
            Pos2::new(rect.right() - 22.0, rect.center().y),
            Vec2::new((galley.size().x + 12.0).max(22.0), 20.0),
        );
        ui.painter()
            .rect_filled(pill, CornerRadius::same(10), p.accent_fill);
        ui.painter()
            .galley(pill.center() - galley.size() * 0.5, galley, Color32::WHITE);
    }
    focus_ring(ui, &resp, p);
    resp
}

/// Closed list of options that opens on click.
pub(crate) fn dropdown(id: &str, width: f32, selected: impl Into<egui::WidgetText>) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(selected)
        .icon(|ui, rect, visuals, _, _| {
            let color = visuals.fg_stroke.color;
            paint_icon(ui.painter(), rect.center(), 13.0, Icon::CaretDown, color);
        })
}

/// Side-by-side options of which exactly one holds. Returns true when it changed.
pub(crate) fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let galleys: Vec<_> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), bold(BODY), p.ink)
        })
        .collect();
    // Allocated as one piece, so that a full row can wrap it to the next line.
    let width = galleys.iter().map(|g| g.size().x + 28.0).sum();
    let (track, group) = ui.allocate_exact_size(Vec2::new(width, CONTROL_HEIGHT), Sense::hover());
    ui.painter().rect_filled(track, RADIUS, p.raised);

    let mut left = track.left();
    for (&(option, label), galley) in options.iter().zip(galleys) {
        let size = Vec2::new(galley.size().x + 28.0, CONTROL_HEIGHT);
        let rect = Rect::from_min_size(Pos2::new(left, track.top()), size);
        left = rect.right();
        let active = *value == option;
        let resp = ui.interact(rect, group.id.with(label), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, active, label));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let fg = if active {
            Color32::WHITE
        } else if resp.hovered() {
            p.ink
        } else {
            p.soft
        };
        if active {
            ui.painter()
                .rect_filled(rect.shrink(3.0), CornerRadius::same(6), p.accent_fill);
        }
        ui.painter().galley_with_override_text_color(
            rect.center() - galley.size() * 0.5,
            galley,
            fg,
        );
        focus_ring(ui, &resp, p);
        if resp.clicked() && !active {
            *value = option;
            changed = true;
        }
    }
    changed
}

/// On/off switch. `label` is read by screen readers; the visible text stands beside it.
pub(crate) fn switch(ui: &mut Ui, p: &Palette, on: &mut bool, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(46.0, 26.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let clicked = resp.clicked();
    if clicked {
        *on = !*on;
    }
    let state = *on;
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, state, label));

    let slide = ui.ctx().animate_bool(resp.id, state);
    let round = CornerRadius::same(13);
    let (fill, outline, knob) = if state {
        (p.accent_fill, p.accent_fill, Color32::WHITE)
    } else {
        (Color32::TRANSPARENT, p.soft, p.soft)
    };
    ui.painter()
        .rect(rect, round, fill, Stroke::new(1.5_f32, outline), StrokeKind::Inside);
    let x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), slide);
    ui.painter()
        .circle_filled(Pos2::new(x, rect.center().y), 8.0, knob);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(15),
            Stroke::new(2.0_f32, p.accent),
            StrokeKind::Outside,
        );
    }
    clicked
}

/// Draws a shortcut such as "Ctrl + Alt + Space" as keyboard keys.
pub(crate) fn keycaps(ui: &mut Ui, p: &Palette, shortcut: &str, size: f32) {
    ui.allocate_ui_with_layout(
        Vec2::new(0.0, size + 16.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for key in shortcut.split(" + ") {
                let galley = ui
                    .painter()
                    .layout_no_wrap(key.to_owned(), bold(size), p.ink);
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new((galley.size().x + 18.0).max(size + 14.0), size + 14.0),
                    Sense::hover(),
                );
                resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, key));
                // The thicker lower edge is what makes it read as a key.
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), p.soft.gamma_multiply(0.6));
                let mut top = rect.shrink(1.0);
                top.max.y -= 2.0;
                ui.painter()
                    .rect_filled(top, CornerRadius::same(5), p.raised);
                ui.painter()
                    .galley(top.center() - galley.size() * 0.5, galley, p.ink);
            }
        },
    );
}

/// Secondary text.
pub(crate) fn soft(text: impl Into<String>, p: &Palette) -> RichText {
    RichText::new(text).size(SMALL).color(p.soft)
}

/// Name of a page.
pub(crate) fn title(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(bold(TITLE)).color(p.ink));
}

pub(crate) fn heading(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(bold(HEADING)).color(p.ink));
}

/// A group of related rows on the page.
pub(crate) fn card(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.card)
        .corner_radius(CARD_RADIUS)
        .inner_margin(Margin::symmetric(18, 6))
}

/// Line between two rows of a card.
pub(crate) fn rule(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, p.line));
}

/// Download progress as a filling line with its percentage.
pub(crate) fn progress(ui: &mut Ui, p: &Palette, fraction: f32, unpacking: bool, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    let round = CornerRadius::same(3);
    ui.painter().rect_filled(rect, round, p.raised);
    let mut done = rect;
    done.set_width(rect.width() * if unpacking { 1.0 } else { fraction });
    ui.painter().rect_filled(done, round, p.accent);
    ui.label(if unpacking {
        soft("Unpacking", p)
    } else {
        soft(format!("{:.0}%", fraction * 100.0), p)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    #[test]
    fn text_colours_meet_wcag_aa_on_every_surface() {
        for dark in [false, true] {
            let p = Palette::for_mode(dark);
            let white = Color32::WHITE;
            let mut pairs = vec![
                (white, p.accent_fill),
                (white, p.red_fill),
                (p.ink, p.accent_wash),
            ];
            for text in [p.ink, p.soft, p.accent, p.red, p.warn] {
                let surfaces = [p.chrome, p.page, p.card, p.raised];
                pairs.extend(surfaces.map(|surface| (text, surface)));
            }
            for (a, b) in pairs {
                let (a_l, b_l) = (luminance(a), luminance(b));
                let ratio = (a_l.max(b_l) + 0.05) / (a_l.min(b_l) + 0.05);
                assert!(ratio >= 4.5, "dark={dark}: {a:?} on {b:?} is {ratio:.2}:1");
            }
        }
    }
}
