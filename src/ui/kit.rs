//! Shared look of the interface: steno paper, ink and pen.
//!
//! Colour carries meaning. Blue is "wet ink": words that may still change, and the
//! place where the keyboard is. Red means the microphone is recording, or an error.

use super::{IconKind, paint_icon};
use egui::{
    Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, Visuals, WidgetInfo, WidgetType,
};
use std::sync::Arc;

pub(crate) const SMALL: f32 = 15.0;
pub(crate) const BODY: f32 = 17.0;
pub(crate) const HEADING: f32 = 25.0;
pub(crate) const TRANSCRIPT: f32 = 22.0;

const CONTROL_HEIGHT: f32 = 34.0;
const RADIUS: CornerRadius = CornerRadius::same(4);

#[derive(Debug, Clone, Copy)]
pub(crate) struct Palette {
    /// Window chrome around the paper.
    pub desk: Color32,
    /// The paper itself.
    pub sheet: Color32,
    /// Hovered or pressed-in areas on either surface.
    pub shade: Color32,
    /// Ruled lines and control outlines.
    pub rule: Color32,
    pub ink: Color32,
    pub ink_soft: Color32,
    /// Wet ink: unconfirmed words, focus, text selection.
    pub pen: Color32,
    pub pen_wash: Color32,
    /// Recording and errors, as text or line.
    pub red: Color32,
    /// Recording, as a filled button under white text.
    pub red_fill: Color32,
    pub warn: Color32,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        let c = Color32::from_rgb;
        if dark {
            Self {
                desk: c(0x10, 0x1F, 0x18),
                sheet: c(0x17, 0x2B, 0x22),
                shade: c(0x23, 0x3B, 0x30),
                rule: c(0x35, 0x50, 0x43),
                ink: c(0xE6, 0xF0, 0xE1),
                ink_soft: c(0xA3, 0xB9, 0xA9),
                pen: c(0xA9, 0xBC, 0xFF),
                pen_wash: c(0x35, 0x48, 0x7C),
                red: c(0xFF, 0x8A, 0x80),
                red_fill: c(0xC4, 0x2B, 0x37),
                warn: c(0xF0, 0xBE, 0x6A),
            }
        } else {
            Self {
                desk: c(0xD3, 0xDF, 0xCF),
                sheet: c(0xED, 0xF3, 0xE9),
                shade: c(0xDF, 0xE9, 0xDB),
                rule: c(0xB4, 0xC8, 0xB3),
                ink: c(0x16, 0x26, 0x1D),
                ink_soft: c(0x43, 0x56, 0x4A),
                pen: c(0x23, 0x40, 0xA6),
                pen_wash: c(0xC2, 0xCE, 0xF2),
                red: c(0xA8, 0x18, 0x27),
                red_fill: c(0xBE, 0x1E, 0x2D),
                warn: c(0x75, 0x46, 0x00),
            }
        }
    }
}

pub(crate) fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("serif".into()))
}

pub(crate) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub(crate) fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "gentium",
            include_bytes!("../../assets/fonts/GentiumBookPlus-Regular.ttf").as_slice(),
        ),
        (
            "alegreya",
            include_bytes!("../../assets/fonts/AlegreyaSans-Medium.ttf").as_slice(),
        ),
        (
            "alegreya-bold",
            include_bytes!("../../assets/fonts/AlegreyaSans-Bold.ttf").as_slice(),
        ),
    ] {
        let mut data = FontData::from_static(bytes);
        if name.starts_with("alegreya") {
            // Its deep descender space makes centred labels sit too high.
            data.tweak.y_offset_factor = 0.09;
        }
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    }

    // Gentium also backs the sans faces: it covers scripts Alegreya lacks.
    let builtin = fonts.families[&FontFamily::Proportional].clone();
    for (family, faces) in [
        (FontFamily::Proportional, vec!["alegreya", "gentium"]),
        (FontFamily::Name("bold".into()), vec!["alegreya-bold", "gentium"]),
        (FontFamily::Name("serif".into()), vec!["gentium"]),
    ] {
        let mut chain: Vec<String> = faces.into_iter().map(str::to_owned).collect();
        chain.extend(builtin.iter().cloned());
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

pub(crate) fn apply_visuals(ctx: &egui::Context, dark: bool) {
    let p = Palette::for_mode(dark);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };

    v.panel_fill = p.sheet;
    v.window_fill = p.sheet;
    v.window_stroke = Stroke::new(1.0_f32, p.rule);
    v.window_corner_radius = RADIUS;
    v.menu_corner_radius = RADIUS;
    v.popup_shadow = egui::Shadow::NONE;
    v.window_shadow = egui::Shadow::NONE;
    v.extreme_bg_color = p.sheet;
    v.faint_bg_color = p.shade;
    v.selection.bg_fill = p.pen_wash;
    v.selection.stroke = Stroke::new(1.0_f32, p.ink);
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.pen);
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.red;

    let w = &mut v.widgets;
    for (state, fill, outline) in [
        (&mut w.noninteractive, p.sheet, p.rule),
        (&mut w.inactive, p.sheet, p.rule),
        (&mut w.hovered, p.shade, p.ink_soft),
        (&mut w.active, p.shade, p.pen),
        (&mut w.open, p.shade, p.ink_soft),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, outline);
        state.fg_stroke = Stroke::new(1.2_f32, p.ink);
        state.corner_radius = RADIUS;
        state.expansion = 0.0;
    }
    // Slider rails need more contrast than a sheet-coloured fill gives.
    w.inactive.bg_fill = p.rule;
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
    Ink,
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
            CornerRadius::same(6),
            Stroke::new(2.0_f32, p.pen),
            StrokeKind::Outside,
        );
    }
}

pub(crate) fn button(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    icon: Option<IconKind>,
    label: &str,
) -> Response {
    button_sized(ui, p, tone, icon, label, CONTROL_HEIGHT)
}

pub(crate) fn button_sized(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    icon: Option<IconKind>,
    label: &str,
    height: f32,
) -> Response {
    let (fill, fg, outline) = match tone {
        Tone::Ink => (p.ink, p.sheet, None),
        Tone::Red => (p.red_fill, Color32::WHITE, None),
        Tone::Plain => (Color32::TRANSPARENT, p.ink, Some(p.rule)),
        Tone::Danger => (Color32::TRANSPARENT, p.red, Some(p.rule)),
    };
    let size = if height > CONTROL_HEIGHT { BODY + 1.0 } else { BODY };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), bold(size), fg);
    let icon_w = if icon.is_some() { 24.0 } else { 0.0 };
    let pad = if height > CONTROL_HEIGHT { 20.0 } else { 12.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(galley.size().x + icon_w + pad * 2.0, height),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

    let fill = match (resp.hovered(), outline.is_some()) {
        (true, true) => p.shade,
        (true, false) => fill.gamma_multiply(0.86),
        _ => fill,
    };
    let stroke = outline.map_or(Stroke::NONE, |c| {
        Stroke::new(1.0_f32, if resp.hovered() { p.ink_soft } else { c })
    });
    ui.painter().rect(rect, RADIUS, fill, stroke, StrokeKind::Inside);

    let mut x = rect.left() + pad;
    if let Some(kind) = icon {
        let icon_rect =
            Rect::from_center_size(Pos2::new(x + 8.0, rect.center().y), Vec2::splat(16.0));
        paint_icon(ui.painter(), icon_rect, kind, fg);
        x += icon_w;
    }
    ui.painter()
        .galley(Pos2::new(x, rect.center().y - galley.size().y * 0.5), galley, fg);
    focus_ring(ui, &resp, p);
    resp
}

/// A word in the top bar; the current one is underlined like a heading.
pub(crate) fn tab(ui: &mut Ui, p: &Palette, label: &str, active: bool) -> Response {
    let height = ui.available_height();
    let fg = if active { p.ink } else { p.ink_soft };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold(BODY + 1.0), fg);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 20.0, height), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, label));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let fg = if resp.hovered() { p.ink } else { fg };
    ui.painter().galley_with_override_text_color(
        rect.center() - galley.size() * 0.5,
        galley,
        fg,
    );
    if active {
        ui.painter().hline(
            rect.x_range().shrink(10.0),
            rect.bottom() - 1.5,
            Stroke::new(3.0_f32, p.ink),
        );
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink2(Vec2::new(2.0, 8.0)),
            RADIUS,
            Stroke::new(2.0_f32, p.pen),
            StrokeKind::Inside,
        );
    }
    resp
}

/// Side-by-side options of which exactly one holds. Returns true when it changed.
pub(crate) fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    p: &Palette,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    // Explicit direction: callers may sit in a right-to-left row.
    ui.allocate_ui_with_layout(
        Vec2::new(0.0, CONTROL_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = -1.0;
            for &(option, label) in options {
                let active = *value == option;
                let fg = if active { p.sheet } else { p.ink };
                let galley = ui.painter().layout_no_wrap(label.to_owned(), bold(BODY), fg);
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new(galley.size().x + 24.0, CONTROL_HEIGHT),
                    Sense::click(),
                );
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::RadioButton, true, active, label)
                });
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                let fill = if active {
                    p.ink
                } else if resp.hovered() {
                    p.shade
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect(
                    rect,
                    CornerRadius::ZERO,
                    fill,
                    Stroke::new(1.0_f32, if active { p.ink } else { p.rule }),
                    StrokeKind::Inside,
                );
                ui.painter()
                    .galley(rect.center() - galley.size() * 0.5, galley, fg);
                focus_ring(ui, &resp, p);
                if resp.clicked() && !active {
                    *value = option;
                    changed = true;
                }
            }
        },
    );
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
        (p.ink, p.ink, p.sheet)
    } else {
        (Color32::TRANSPARENT, p.ink_soft, p.ink_soft)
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
            Stroke::new(2.0_f32, p.pen),
            StrokeKind::Outside,
        );
    }
    clicked
}

/// Draws a shortcut such as "Ctrl + Alt + Space" as keyboard keys.
pub(crate) fn keycaps(ui: &mut Ui, p: &Palette, shortcut: &str, size: f32) {
    ui.allocate_ui_with_layout(
        Vec2::new(0.0, size + 14.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for key in shortcut.split(" + ") {
                let galley = ui.painter().layout_no_wrap(key.to_owned(), bold(size), p.ink);
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new((galley.size().x + 16.0).max(size + 12.0), size + 12.0),
                    Sense::hover(),
                );
                resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, key));
                // The thicker lower edge is what makes it read as a key.
                ui.painter().rect_filled(rect, RADIUS, p.ink_soft);
                let mut top = rect.shrink(1.0);
                top.max.y -= 2.0;
                ui.painter().rect_filled(top, CornerRadius::same(3), p.sheet);
                ui.painter()
                    .galley(top.center() - galley.size() * 0.5, galley, p.ink);
            }
        },
    );
}

pub(crate) fn soft(text: impl Into<String>, p: &Palette) -> RichText {
    RichText::new(text).size(SMALL).color(p.ink_soft)
}

pub(crate) fn heading(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(serif(HEADING)).color(p.ink));
}

/// Full-width ruled line, as between entries on a page.
pub(crate) fn rule(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, p.rule));
}

/// Download progress as a filling line with its percentage.
pub(crate) fn progress(ui: &mut Ui, p: &Palette, fraction: f32, unpacking: bool, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    let round = CornerRadius::same(3);
    ui.painter().rect_filled(rect, round, p.rule);
    let mut done = rect;
    done.set_width(rect.width() * if unpacking { 1.0 } else { fraction });
    ui.painter().rect_filled(done, round, p.ink);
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
            let mut pairs = vec![(p.sheet, p.ink), (Color32::WHITE, p.red_fill), (p.ink, p.pen_wash)];
            for text in [p.ink, p.ink_soft, p.pen, p.red, p.warn] {
                pairs.extend([p.desk, p.sheet, p.shade].map(|surface| (text, surface)));
            }
            for (a, b) in pairs {
                let (a_l, b_l) = (luminance(a), luminance(b));
                let ratio = (a_l.max(b_l) + 0.05) / (a_l.min(b_l) + 0.05);
                assert!(ratio >= 4.5, "dark={dark}: {a:?} on {b:?} is {ratio:.2}:1");
            }
        }
    }
}
