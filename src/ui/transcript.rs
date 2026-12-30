//! Transcript editor for every script.
//!
//! egui places one glyph per character, left to right. That breaks Hindi, Urdu, Persian,
//! Thai and many more, so this text is shaped, ordered and drawn by `cosmic-text`, which
//! also picks a fitting system font for each script.

use super::kit::Palette;
use crate::types::append_phrase;
use cosmic_text::{
    Action, Affinity, Attrs, Buffer, Cursor, Edit, Editor, Family, FontSystem, Metrics, Motion,
    Selection, Shaping, SwashCache, Weight, Wrap, fontdb,
};
use egui::{
    Color32, ColorImage, Event, EventFilter, Key, Modifiers, Pos2, Rect, Response, Sense,
    TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo,
};
use std::sync::Arc;

const FONT_SIZE: f32 = 19.0;
const LINE_HEIGHT: f32 = 34.0;
/// Pixels around the text, because some glyphs reach past their line.
const BLEED: i32 = 8;

#[derive(Clone, PartialEq)]
struct Style {
    width: f32,
    scale: f32,
    ink: Color32,
    pending: Color32,
}

pub(crate) struct Transcript {
    fonts: FontSystem,
    glyphs: SwashCache,
    editor: Editor<'static>,
    committed: String,
    pending: String,
    style: Option<Style>,
    undo: egui::util::undoer::Undoer<String>,
    texture: Option<TextureHandle>,
    /// Vertical offset and size of what `texture` holds; `None` after a text change.
    painted: Option<(i32, [usize; 2])>,
    /// A letter was found that no installed font has.
    pub missing_font: bool,
}

fn attrs(color: Color32) -> Attrs<'static> {
    Attrs::new()
        .family(Family::Name("Inter"))
        .weight(Weight::MEDIUM)
        .color(cosmic_text::Color::rgb(color.r(), color.g(), color.b()))
}

impl Transcript {
    pub fn new() -> Self {
        let bundled = fontdb::Source::Binary(Arc::new(
            include_bytes!("../../assets/fonts/Inter-Medium.ttf").as_slice(),
        ));
        Self::with_fonts(FontSystem::new_with_fonts([bundled]))
    }

    fn with_fonts(fonts: FontSystem) -> Self {
        let mut buffer = Buffer::new_empty(Metrics::new(FONT_SIZE, LINE_HEIGHT));
        buffer.set_wrap(Wrap::WordOrGlyph);
        Self {
            fonts,
            glyphs: SwashCache::new(),
            editor: Editor::new(buffer),
            committed: String::new(),
            pending: String::new(),
            style: None,
            undo: Default::default(),
            texture: None,
            painted: None,
            missing_font: false,
        }
    }

    /// Cursor at a byte offset of the whole text.
    fn cursor_at(text: &str, offset: usize) -> Cursor {
        let before = &text[..offset];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        Cursor::new_with_affinity(
            before.matches('\n').count(),
            offset - line_start,
            Affinity::Before,
        )
    }

    fn cursor_is_valid(&self, cursor: Cursor) -> bool {
        self.editor.with_buffer(|b| {
            b.lines
                .get(cursor.line)
                .is_some_and(|l| l.text().is_char_boundary(cursor.index))
        })
    }

    fn rebuild(&mut self, cursor: Cursor) {
        let style = self.style.clone().expect("style is set before the first layout");
        let mut full = self.committed.clone();
        append_phrase(&mut full, &self.pending);
        let (settled, open) = full.split_at(self.committed.len());

        let fonts = &mut self.fonts;
        self.editor.with_buffer_mut(|b| {
            b.set_metrics_and_size(
                Metrics::new(FONT_SIZE, LINE_HEIGHT).scale(style.scale),
                Some((style.width * style.scale).floor()),
                None,
            );
            b.set_rich_text(
                [(settled, attrs(style.ink)), (open, attrs(style.pending))],
                &attrs(style.ink),
                Shaping::Advanced,
                None,
            );
            b.shape_until_scroll(fonts, false);
        });
        self.missing_font = self
            .editor
            .with_buffer(|b| b.layout_runs().any(|r| r.glyphs.iter().any(|g| g.glyph_id == 0)));
        let cursor = if self.cursor_is_valid(cursor) {
            cursor
        } else {
            Self::cursor_at(&self.committed, self.committed.len())
        };
        self.editor.set_cursor(cursor);
        self.painted = None;
    }

    fn sync(&mut self, committed: &str, pending: &str, style: Style) {
        let restyled = self.style.as_ref() != Some(&style);
        if !restyled && self.committed == committed && self.pending == pending {
            return;
        }
        // Dictation keeps the cursor at the end, unless it was put elsewhere to edit.
        let old_end = Self::cursor_at(&self.committed, self.committed.len());
        let now = self.editor.cursor();
        let followed = (now.line, now.index) >= (old_end.line, old_end.index);
        if self.committed != committed {
            self.editor.set_selection(Selection::None);
        }
        self.style = Some(style);
        self.committed = committed.to_owned();
        self.pending = pending.to_owned();
        self.rebuild(if followed {
            Self::cursor_at(committed, committed.len())
        } else {
            now
        });
    }

    /// Takes over what the user changed. Words that are still being recognised cannot be
    /// edited, so a change that reaches into them is dropped.
    fn read_back(&mut self) {
        let edited = self.editor.with_buffer(|b| {
            b.lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n")
        });
        let mut full = self.committed.clone();
        append_phrase(&mut full, &self.pending);
        if edited == full {
            return;
        }
        let open = full.split_off(self.committed.len());
        if let Some(settled) = edited.strip_suffix(&open) {
            self.committed = settled.to_owned();
        }
        let cursor = self.editor.cursor();
        self.rebuild(cursor);
    }

    fn act(&mut self, action: Action) {
        self.editor.action(&mut self.fonts, action);
    }

    fn move_cursor(&mut self, motion: Motion, select: bool) {
        if !select {
            self.editor.set_selection(Selection::None);
        } else if self.editor.selection() == Selection::None {
            self.editor.set_selection(Selection::Normal(self.editor.cursor()));
        }
        self.act(Action::Motion(motion));
    }

    fn insert(&mut self, text: &str) {
        self.editor.delete_selection();
        self.editor.insert_string(text, None);
    }

    fn select_all(&mut self) {
        self.editor.set_selection(Selection::Normal(Cursor::new(0, 0)));
        self.act(Action::Motion(Motion::BufferEnd));
    }

    fn key(&mut self, key: Key, m: Modifiers) {
        let motion = match key {
            Key::ArrowLeft if m.command => Motion::LeftWord,
            Key::ArrowRight if m.command => Motion::RightWord,
            Key::ArrowLeft => Motion::Left,
            Key::ArrowRight => Motion::Right,
            Key::ArrowUp => Motion::Up,
            Key::ArrowDown => Motion::Down,
            Key::Home if m.command => Motion::BufferStart,
            Key::End if m.command => Motion::BufferEnd,
            Key::Home => Motion::Home,
            Key::End => Motion::End,
            Key::A if m.command => return self.select_all(),
            Key::Enter => return self.act(Action::Enter),
            Key::Backspace | Key::Delete => {
                if m.command && self.editor.selection() == Selection::None {
                    let back = key == Key::Backspace;
                    let word = if back { Motion::PreviousWord } else { Motion::NextWord };
                    self.move_cursor(word, true);
                }
                return self.act(if key == Key::Backspace {
                    Action::Backspace
                } else {
                    Action::Delete
                });
            }
            Key::Z | Key::Y if m.command => {
                let state = if key == Key::Y || m.shift {
                    self.undo.redo(&self.committed)
                } else {
                    self.undo.undo(&self.committed)
                };
                if let Some(state) = state.cloned() {
                    self.committed = state;
                    self.editor.set_selection(Selection::None);
                    self.rebuild(Self::cursor_at(&self.committed, self.committed.len()));
                }
                return;
            }
            _ => return,
        };
        self.move_cursor(motion, m.shift);
    }

    /// Shows the editable `committed` text, followed by `pending` words in another colour.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        committed: &mut String,
        pending: &str,
        min_height: f32,
    ) -> Response {
        let scale = ui.ctx().pixels_per_point();
        let width = ui.available_width();
        self.sync(
            committed,
            pending,
            Style { width, scale, ink: p.ink, pending: p.accent },
        );

        let height = self
            .editor
            .with_buffer(|b| b.layout_runs().last().map_or(0.0, |r| r.line_top + r.line_height))
            / scale;
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(width, height.max(min_height)),
            Sense::click_and_drag(),
        );
        let resp = resp.on_hover_cursor(egui::CursorIcon::Text);

        // Whole pixels, or the texture would be blurred.
        let origin = Pos2::new(
            (rect.left() * scale).round() / scale,
            (rect.top() * scale).round() / scale,
        );
        let mut touched = false;
        if let Some(pos) = resp.interact_pointer_pos() {
            let at = (pos - origin) * scale;
            let (x, y) = (at.x as i32, at.y as i32);
            let (pressed, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.modifiers.shift));
            if pressed {
                resp.request_focus();
                self.act(if shift { Action::Drag { x, y } } else { Action::Click { x, y } });
            } else if resp.triple_clicked() {
                self.act(Action::TripleClick { x, y });
            } else if resp.double_clicked() {
                self.act(Action::DoubleClick { x, y });
            } else if resp.dragged() && resp.drag_delta() != Vec2::ZERO {
                self.act(Action::Drag { x, y });
                touched = true;
            }
        }

        if resp.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    resp.id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            for event in ui.input(|i| i.events.clone()) {
                match event {
                    Event::Text(text) | Event::Paste(text) => self.insert(&text.replace('\r', "")),
                    // shortcut: text under composition is not previewed here, the input
                    // method shows it itself. Draw it once someone's input method does not.
                    Event::Ime(egui::ImeEvent::Commit(text)) => self.insert(&text),
                    Event::Copy | Event::Cut => {
                        if let Some(text) = self.editor.copy_selection() {
                            ui.ctx().copy_text(text);
                            if matches!(event, Event::Cut) {
                                self.editor.delete_selection();
                            }
                        }
                    }
                    Event::Key { key, pressed: true, modifiers, .. } => self.key(key, modifiers),
                    _ => continue,
                }
                touched = true;
                self.read_back();
            }
        }
        if *committed != self.committed {
            committed.clone_from(&self.committed);
        }
        let now = ui.input(|i| i.time);
        self.undo.feed_state(now, &self.committed);

        self.paint(ui, p, origin, rect, &resp, touched);
        let text = self.committed.clone();
        resp.widget_info(|| WidgetInfo::text_edit(true, &text, &text));
        resp
    }

    fn paint(
        &mut self,
        ui: &Ui,
        p: &Palette,
        origin: Pos2,
        rect: Rect,
        resp: &Response,
        follow_cursor: bool,
    ) {
        let scale = ui.ctx().pixels_per_point();
        let painter = ui.painter();

        if let Some((start, end)) = self.editor.selection_bounds() {
            self.editor.with_buffer(|b| {
                for run in b.layout_runs() {
                    if run.line_i < start.line || run.line_i > end.line {
                        continue;
                    }
                    for (x, w) in run.highlight(start, end) {
                        painter.rect_filled(
                            Rect::from_min_size(
                                origin + Vec2::new(x, run.line_top) / scale,
                                Vec2::new(w, run.line_height) / scale,
                            ),
                            2.0,
                            p.accent_wash,
                        );
                    }
                }
            });
        }

        // Only the visible part becomes a texture, however long the text is.
        let visible = rect.intersect(ui.clip_rect());
        if visible.is_positive() {
            let top = ((visible.top() - origin.y) * scale).floor() as i32 - BLEED;
            let size = [
                (rect.width() * scale).ceil() as usize + 2 * BLEED as usize,
                (visible.height() * scale).ceil() as usize + 2 * BLEED as usize,
            ];
            if self.painted != Some((top, size)) {
                let image = self.rasterize(top, size);
                match &mut self.texture {
                    Some(texture) => texture.set(image, TextureOptions::NEAREST),
                    None => {
                        self.texture = Some(ui.ctx().load_texture(
                            "transcript",
                            image,
                            TextureOptions::NEAREST,
                        ))
                    }
                }
                self.painted = Some((top, size));
            }
            if let Some(texture) = &self.texture {
                let min = origin + Vec2::new(-BLEED as f32, top as f32) / scale;
                painter.image(
                    texture.id(),
                    Rect::from_min_size(min, Vec2::new(size[0] as f32, size[1] as f32) / scale),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }

        if resp.has_focus()
            && let Some((x, y)) = self.editor.cursor_position()
        {
            let caret = Rect::from_min_size(
                origin + Vec2::new(x as f32, y as f32) / scale + Vec2::new(0.0, 5.0),
                Vec2::new(2.0, LINE_HEIGHT - 10.0),
            );
            painter.rect_filled(caret, 1.0, p.accent);
            if follow_cursor {
                ui.scroll_to_rect(caret.expand(8.0), None);
            }
            // Tells the system where to open its input method window.
            ui.ctx().output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput { rect, cursor_rect: caret });
            });
        }
    }

    fn rasterize(&mut self, top: i32, size: [usize; 2]) -> ColorImage {
        let Self { fonts, glyphs, editor, .. } = self;
        let mut image = ColorImage::new(size, Color32::TRANSPARENT);
        editor.with_buffer(|b| {
            for run in b.layout_runs() {
                if run.line_top + run.line_height < top as f32
                    || run.line_top > top as f32 + size[1] as f32
                {
                    continue;
                }
                for glyph in run.glyphs {
                    let at = glyph.physical((0.0, run.line_y), 1.0);
                    let color = glyph.color_opt.unwrap_or(cosmic_text::Color::rgb(0, 0, 0));
                    glyphs.with_pixels(fonts, at.cache_key, color, |x, y, c| {
                        let (x, y) = (at.x + x + BLEED, at.y + y - top);
                        if c.a() == 0
                            || !(0..size[0] as i32).contains(&x)
                            || !(0..size[1] as i32).contains(&y)
                        {
                            return;
                        }
                        let px = &mut image.pixels[y as usize * size[0] + x as usize];
                        *px = px.blend(Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), c.a()));
                    });
                }
            }
        });
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_text(committed: &str, pending: &str) -> Transcript {
        let mut t = Transcript::new();
        let style = Style {
            width: 600.0,
            scale: 1.0,
            ink: Color32::WHITE,
            pending: Color32::BLUE,
        };
        t.sync(committed, pending, style);
        t
    }

    #[test]
    fn urdu_runs_right_to_left_and_joins_letters() {
        let t = with_text("\u{0633}\u{0644}\u{0627}\u{0645}", "");
        t.editor.with_buffer(|b| {
            let run = b.layout_runs().next().unwrap();
            assert!(run.rtl);
            let first = run.glyphs.iter().min_by_key(|g| g.start).unwrap();
            let last = run.glyphs.iter().max_by_key(|g| g.start).unwrap();
            assert!(first.x > last.x, "the first letter stands rightmost");
        });
    }

    #[test]
    fn editing_keeps_pending_words_out_of_the_text() {
        let mut t = with_text("one two", "three");
        t.insert("!");
        t.read_back();
        assert_eq!((t.committed.as_str(), t.pending.as_str()), ("one two!", "three"));
        t.act(Action::Motion(Motion::BufferEnd));
        t.act(Action::Backspace);
        t.read_back();
        assert_eq!((t.committed.as_str(), t.pending.as_str()), ("one two!", "three"));
    }

    #[test]
    fn backspace_removes_a_whole_devanagari_cluster_or_mark() {
        let mut t = with_text("\u{0939}\u{093F}\u{0928}\u{094D}\u{0926}\u{0940}", "");
        t.act(Action::Backspace);
        t.read_back();
        assert!(t.committed.starts_with("\u{0939}\u{093F}\u{0928}"));
        assert!(t.committed.chars().count() < 6);
    }
}
