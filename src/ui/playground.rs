use super::kit::{self, Palette, Tone};
use super::{IconKind, VocalizeApp};
use crate::models::ModelManager;
use crate::types::{DictationState, DictationTarget, ModelEngine, ModelInfo, NavSection};
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{
    Align, Color32, ComboBox, Frame, Layout, Margin, Pos2, RichText, ScrollArea, Shape, Stroke,
    TextEdit, TextFormat, Ui, Vec2,
};
use std::collections::VecDeque;

/// Height of one ruled line; the transcript is set on it.
const LINE: f32 = 38.0;
/// How far the ruled line sits above the bottom of its row, just under the baseline.
const RULE_LIFT: f32 = 6.0;
const MARGIN_RULE_X: f32 = 56.0;

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let missing_asr = !app.is_active_model_installed();
    let needs_vad = app
        .active_model_info()
        .is_none_or(|m| m.engine == ModelEngine::TinyAsr);
    let missing_vad = needs_vad && !app.model_manager.is_vad_installed();
    let missing = missing_asr || missing_vad;

    egui::TopBottomPanel::bottom("dictate_dock")
        .show_separator_line(false)
        .frame(Frame::new().fill(p.desk).inner_margin(Margin::symmetric(18, 14)))
        .show_inside(ui, |ui| show_dock(app, ui, p, missing));

    egui::TopBottomPanel::top("dictate_setup")
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(p.sheet)
                .inner_margin(Margin { left: 72, right: 40, top: 16, bottom: 14 }),
        )
        .show_inside(ui, |ui| {
            show_setup(app, ui, p);
            if missing {
                ui.add_space(14.0);
                show_missing_model(app, ui, p, missing_asr);
            }
        });

    let sheet = ui.available_rect_before_wrap().bottom();
    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.sheet))
        .show_inside(ui, |ui| show_page(app, ui, p, missing));

    // The margin rule doubles as the recording light.
    ui.painter().vline(
        ui.max_rect().left() + MARGIN_RULE_X,
        ui.max_rect().top()..=sheet,
        if app.dictation_state == DictationState::Listening {
            Stroke::new(3.0_f32, p.red_fill)
        } else {
            Stroke::new(1.0_f32, p.red.gamma_multiply(0.45))
        },
    );
}

/// Name of a language in this model. Pack names list their languages in the same
/// order as the codes, e.g. "Hindi, Marathi, Urdu" for `hi, mr, ur`.
fn language_name(model: Option<&ModelInfo>, code: &str) -> String {
    if code.eq_ignore_ascii_case("auto") {
        return "Detect language".to_owned();
    }
    model
        .and_then(|m| {
            let names: Vec<&str> = m.name.split(", ").collect();
            let at = m.languages.iter().position(|l| l.eq_ignore_ascii_case(code))?;
            (names.len() == m.languages.len()).then(|| names[at].to_owned())
        })
        .unwrap_or_else(|| code.to_uppercase())
}

fn show_setup(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let model = app.active_model_info().cloned();
    let languages = model.as_ref().map_or_else(Vec::new, |m| m.languages.clone());
    let idle = app.dictation_state == DictationState::Idle;

    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(idle, |ui| {
            ui.horizontal(|ui| {
                ui.label(kit::soft("I speak", p));
                let selected = if app.config.auto_detect_language {
                    "Detect language".to_owned()
                } else {
                    language_name(model.as_ref(), &app.config.language)
                };
                ComboBox::from_id_salt("dictate_language")
                    .width(150.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        if languages.len() > 1
                            && app.is_tinylid_installed()
                            && ui
                                .selectable_label(
                                    app.config.auto_detect_language,
                                    "Detect language",
                                )
                                .clicked()
                        {
                            app.config.auto_detect_language = true;
                            app.save_config();
                        }
                        for lang in &languages {
                            let current = !app.config.auto_detect_language
                                && app.config.language.eq_ignore_ascii_case(lang);
                            if ui
                                .selectable_label(current, language_name(model.as_ref(), lang))
                                .clicked()
                            {
                                app.config.auto_detect_language = false;
                                app.config.language = lang.clone();
                                app.save_config();
                            }
                        }
                    });
                if kit::button(ui, p, Tone::Plain, None, "Other languages").clicked() {
                    app.active_section = NavSection::Models;
                }
            });
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(kit::soft("Type into", p));
            kit::choice(
                ui,
                p,
                &mut app.dictation_target,
                &[
                    (DictationTarget::Playground, "This page"),
                    (DictationTarget::SystemWide, "Another app"),
                ],
            );
        });
    });
}

fn show_missing_model(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette, missing_asr: bool) {
    // Same order as the download itself: the voice model pulls the VAD helper along.
    let wanted = if missing_asr {
        app.active_model_info().cloned()
    } else {
        Some(ModelManager::vad_info())
    };
    let Some(wanted) = wanted else {
        ui.label(RichText::new("Choose a voice model to start dictating.").color(p.ink));
        if kit::button(ui, p, Tone::Ink, None, "Choose a model").clicked() {
            app.active_section = NavSection::Models;
        }
        return;
    };

    kit::heading(
        ui,
        p,
        if missing_asr {
            "Download a voice model to start"
        } else {
            "One small file is missing"
        },
    );
    ui.label(kit::soft(
        if missing_asr {
            format!(
                "The model for {} is a {:.0} MB download. After that, speech is recognised on this computer and never sent anywhere.",
                wanted.name,
                wanted.size_mb()
            )
        } else {
            "The speech detector (Silero VAD, 2 MB) tells Vocalize when you start and stop talking."
                .to_owned()
        },
        p,
    ));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let running = app
            .active_downloads
            .get(&wanted.id)
            .or_else(|| app.active_downloads.get("silero_vad"));
        if let Some(progress) = running {
            kit::progress(ui, p, progress.fraction(), progress.decompressing, 220.0);
        } else if kit::button(ui, p, Tone::Ink, Some(IconKind::Download), "Download").clicked() {
            app.start_download(wanted);
        }
    });
}

fn show_dock(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette, missing: bool) {
    let state = app.dictation_state;
    ui.horizontal(|ui| {
        let (tone, icon, label) = match state {
            DictationState::Idle => (Tone::Ink, IconKind::Mic, "Start dictation"),
            DictationState::LoadingModel => (Tone::Plain, IconKind::Mic, "Loading voice model"),
            DictationState::Listening => (Tone::Red, IconKind::Stop, "Stop dictation"),
            DictationState::Finalizing => (Tone::Plain, IconKind::Stop, "Finishing"),
        };
        let enabled = match state {
            DictationState::Idle => !missing,
            DictationState::Listening => true,
            _ => false,
        };
        let record = ui
            .add_enabled_ui(enabled, |ui| {
                kit::button_sized(ui, p, tone, Some(icon), label, 48.0)
            })
            .inner;
        if record.clicked() {
            if state == DictationState::Idle {
                app.start_dictation(app.dictation_target);
            } else {
                app.stop_dictation();
            }
        }

        if app.config.global_shortcut_enabled {
            ui.add_space(8.0);
            kit::keycaps(ui, p, &app.config.shortcut.display_label(), kit::SMALL);
            ui.label(kit::soft("works in any app", p));
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let words = app.committed_transcript.split_whitespace().count();
            ui.add_enabled_ui(!app.committed_transcript.is_empty(), |ui| {
                if kit::button(ui, p, Tone::Plain, Some(IconKind::Trash), "Clear").clicked() {
                    app.committed_transcript.clear();
                    app.interim_transcript.clear();
                }
                if kit::button(ui, p, Tone::Plain, Some(IconKind::Copy), "Copy").clicked() {
                    ui.ctx().copy_text(app.committed_transcript.clone());
                    app.set_banner("Copied the text", false);
                }
            });
            if words > 0 {
                let unit = if words == 1 { "word" } else { "words" };
                ui.label(kit::soft(format!("{words} {unit}"), p));
            }
        });
    });
}

fn on_ruled_line(color: Color32) -> TextFormat {
    TextFormat {
        font_id: kit::serif(kit::TRANSCRIPT),
        color,
        line_height: Some(LINE),
        valign: Align::BOTTOM,
        ..Default::default()
    }
}

fn show_page(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette, missing: bool) {
    let page_height = ui.max_rect().height();
    ScrollArea::vertical()
        .id_salt("transcript_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin { left: 72, right: 40, top: 0, bottom: 0 })
                .show(ui, |ui| show_transcript(app, ui, p, page_height, missing));
        });
}

fn show_transcript(
    app: &mut VocalizeApp,
    ui: &mut Ui,
    p: &Palette,
    page_height: f32,
    missing: bool,
) {
    let width = ui.available_width();
    let rules = ui.painter().add(Shape::Noop);
    let editor_id = egui::Id::new("transcript_editor");

    let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
        let mut job = LayoutJob::single_section(text.to_owned(), on_ruled_line(p.ink));
        job.wrap.max_width = wrap;
        ui.fonts(|f| f.layout_job(job))
    };
    let output = TextEdit::multiline(&mut app.committed_transcript)
        .id(editor_id)
        .frame(false)
        .margin(Margin::ZERO)
        .desired_width(width)
        .min_size(Vec2::new(width, page_height))
        .layouter(&mut layouter)
        .show(ui);

    if app.transcript_cursor_to_end {
        let end = CCursor::new(app.committed_transcript.chars().count());
        let mut state = output.state;
        state.cursor.set_char_range(Some(CCursorRange::one(end)));
        state.store(ui.ctx(), editor_id);
        app.transcript_cursor_to_end = false;
    }

    let origin = output.galley_pos;
    let end = output.galley.pos_from_cursor(&output.galley.end());
    let mut tail = Pos2::new(origin.x + end.max.x, origin.y + end.min.y);
    let here = app.active_target == DictationTarget::Playground;
    let recording = app.dictation_state == DictationState::Listening;

    // Words that may still change follow on the same line in wet ink.
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    if here && !app.interim_transcript.is_empty() {
        let space = if app.committed_transcript.is_empty() { "" } else { " " };
        job.append(
            &format!("{space}{}", app.interim_transcript),
            end.max.x,
            on_ruled_line(p.pen),
        );
    } else if app.committed_transcript.is_empty() {
        let hint = match app.dictation_state {
            DictationState::LoadingModel => "Loading the voice model.",
            DictationState::Finalizing => "Finishing the last words.",
            DictationState::Listening if here => "",
            DictationState::Listening => "Your words go to the app you have focused.",
            DictationState::Idle if missing => "",
            DictationState::Idle => {
                "Start dictation and speak. Your words appear here, and you can edit them."
            }
        };
        job.append(hint, 0.0, on_ruled_line(p.ink_soft));
    }
    if !job.is_empty() {
        let galley = ui.fonts(|f| f.layout_job(job));
        let wet_end = galley.pos_from_cursor(&galley.end());
        tail = Pos2::new(origin.x + wet_end.max.x, tail.y + wet_end.min.y);
        ui.painter()
            .galley(Pos2::new(origin.x, origin.y + end.min.y), galley, p.pen);
    }

    // The voice fills the rest of the line, or the next one when this is nearly full.
    if recording {
        let right = origin.x + width;
        if right - tail.x < 160.0 {
            tail = Pos2::new(origin.x, tail.y + LINE);
        }
        let time = ui.input(|i| i.time) as f32;
        ui.painter().add(voice_stroke(
            &app.level_history,
            Pos2::new(tail.x + 12.0, tail.y + LINE * 0.58),
            right,
            time,
            Stroke::new(2.0_f32, p.pen),
        ));
    }

    // Keep the live line inside the scrollable page once it runs past the text box.
    let used = output.response.rect.bottom();
    if tail.y + LINE > used {
        ui.allocate_space(Vec2::new(width, tail.y + LINE - used));
    }

    let rows = ((ui.min_rect().bottom() - origin.y) / LINE).ceil() as usize;
    let lines = (1..=rows)
        .map(|row| {
            let y = origin.y + row as f32 * LINE - RULE_LIFT;
            Shape::hline(
                (origin.x - 16.0)..=(origin.x + width + 40.0),
                y,
                Stroke::new(1.0_f32, p.rule.gamma_multiply(0.7)),
            )
        })
        .collect();
    ui.painter().set(rules, Shape::Vec(lines));
}

/// The microphone level as a pen stroke. New sound enters at the right edge and
/// travels towards the words it is about to become.
fn voice_stroke(
    levels: &VecDeque<f32>,
    start: Pos2,
    right: f32,
    time: f32,
    stroke: Stroke,
) -> Shape {
    let width = right - start.x;
    let level_at = |u: f32| {
        let x = u.clamp(0.0, 1.0) * levels.len().saturating_sub(1) as f32;
        let at = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        egui::lerp(at(x as usize)..=at(x as usize + 1), x.fract())
    };
    let steps = (width / 1.5) as usize;
    let points = (0..=steps)
        .map(|i| {
            let x = i as f32 * 1.5;
            let u = x / width;
            let settle = (u * 5.0).min(1.0);
            // Two unrelated waves, so it looks written by hand instead of generated.
            let shape = (x * 0.30 + time * 9.0).sin() * 0.65 + (x * 0.17 + time * 5.0).sin() * 0.35;
            Pos2::new(start.x + x, start.y + shape * level_at(u) * settle * 15.0)
        })
        .collect();
    Shape::line(points, stroke)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_names_come_from_the_pack_name() {
        let hindi = ModelManager::find_by_id("hi-mr-ur");
        assert_eq!(language_name(hindi.as_ref(), "mr"), "Marathi");
        // Names that do not list the languages one by one fall back to the code.
        let parakeet = ModelManager::find_by_id("parakeet-tdt-0.6b-v3");
        assert_eq!(language_name(parakeet.as_ref(), "de"), "DE");
        assert_eq!(language_name(parakeet.as_ref(), "auto"), "Detect language");
    }
}
