use super::VocalizeApp;
use super::kit::{self, Icon, Palette, Tone};
use crate::models::ModelManager;
use crate::types::{
    DictationState, DictationTarget, ModelEngine, ModelInfo, NavSection, count_words,
};
use egui::{
    Align, Align2, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Ui, Vec2,
};
use std::collections::VecDeque;

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let missing_asr = !app.is_active_model_installed();
    let needs_vad = app
        .active_model_info()
        .is_none_or(|m| m.engine == ModelEngine::TinyAsr);
    let missing_vad = needs_vad && !app.model_manager.is_vad_installed();
    let missing = missing_asr || missing_vad;

    egui::TopBottomPanel::bottom("dictate_dock")
        .show_separator_line(false)
        .frame(Frame::new().inner_margin(Margin { left: 0, right: 0, top: 12, bottom: 20 }))
        .show_inside(ui, |ui| show_dock(app, ui, p, missing));

    ui.horizontal(|ui| {
        kit::title(ui, p, "Dictate");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            show_language(app, ui);
        });
    });
    ui.add_space(12.0);
    if missing {
        kit::card(p).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            show_missing_model(app, ui, p, missing_asr);
        });
        ui.add_space(12.0);
    }
    show_transcript(app, ui, p, missing);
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

fn show_language(app: &mut VocalizeApp, ui: &mut Ui) {
    let model = app.active_model_info().cloned();
    let languages = model.as_ref().map_or_else(Vec::new, |m| m.languages.clone());
    let selected = if app.config.auto_detect_language {
        "Detect language".to_owned()
    } else {
        language_name(model.as_ref(), &app.config.language)
    };
    let idle = app.dictation_state == DictationState::Idle;

    ui.add_enabled_ui(idle, |ui| {
        kit::dropdown("dictate_language", 170.0, selected)
            .show_ui(ui, |ui| {
                if languages.len() > 1
                    && app.is_tinylid_installed()
                    && ui
                        .selectable_label(app.config.auto_detect_language, "Detect language")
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
                ui.separator();
                if ui.selectable_label(false, "Other languages").clicked() {
                    app.active_section = NavSection::Models;
                }
            });
    })
    .response
    .on_hover_text("The language you speak");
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
        if kit::button(ui, p, Tone::Primary, None, "Choose a model").clicked() {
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
        } else if kit::button(ui, p, Tone::Primary, Some(Icon::Download), "Download").clicked() {
            app.start_download(wanted);
        }
    });
}

fn show_dock(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette, missing: bool) {
    let state = app.dictation_state;
    kit::card(p).inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (tone, icon, label) = match state {
                DictationState::Idle => (Tone::Primary, Icon::Mic, "Start dictation"),
                DictationState::LoadingModel => (Tone::Plain, Icon::Mic, "Loading voice model"),
                DictationState::Listening => (Tone::Red, Icon::Stop, "Stop dictation"),
                DictationState::Finalizing => (Tone::Plain, Icon::Stop, "Finishing"),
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

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_enabled_ui(!app.committed_transcript.is_empty(), |ui| {
                    if kit::icon_button(ui, p, Icon::Trash, "Clear the text").clicked() {
                        app.committed_transcript.clear();
                        app.interim_transcript.clear();
                    }
                    if kit::icon_button(ui, p, Icon::Copy, "Copy the text").clicked() {
                        ui.ctx().copy_text(app.committed_transcript.clone());
                        app.set_banner("Copied the text", false);
                    }
                });
                let words = count_words(&app.committed_transcript);
                if words > 0 {
                    let unit = if words == 1 { "word" } else { "words" };
                    ui.label(kit::soft(format!("{words} {unit}"), p));
                }
                ui.add_space(8.0);

                if state == DictationState::Listening {
                    show_voice(ui, p, &app.level_history);
                    return;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(12.0);
                    ui.label(kit::soft("Type into", p));
                    ui.add_space(4.0);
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
        });
    });
}

/// The microphone level as bars; new sound enters at the right.
fn show_voice(ui: &mut Ui, p: &Palette, levels: &VecDeque<f32>) {
    const STEP: f32 = 7.0;
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width() - 12.0, 40.0), Sense::hover());
    let bars = ((rect.width() / STEP) as usize).min(levels.len());
    for (i, level) in levels.iter().rev().take(bars).enumerate() {
        let center = Pos2::new(rect.right() - (i as f32 + 0.5) * STEP, rect.center().y);
        let bar = Rect::from_center_size(center, Vec2::new(4.0, 4.0 + level * 34.0));
        let age = i as f32 / bars as f32;
        ui.painter()
            .rect_filled(bar, 2.0, p.accent.gamma_multiply(1.0 - age * 0.7));
    }
}

fn show_transcript(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette, missing: bool) {
    if app.transcript.missing_font {
        ui.horizontal(|ui| {
            kit::icon(ui, 18.0, Icon::Alert, p.warn);
            ui.label(
                RichText::new(
                    "No font on this computer has some of these letters. Install the Noto fonts to see them.",
                )
                .size(kit::SMALL)
                .color(p.warn),
            );
        });
    }
    let page = ui.available_rect_before_wrap();
    ScrollArea::vertical()
        .id_salt("transcript_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            // Longer lines are hard to follow.
            ui.set_max_width((ui.available_width() - 14.0).min(820.0));
            app.transcript.show(
                ui,
                p,
                &mut app.committed_transcript,
                &app.interim_transcript,
                page.height() - 4.0,
            );
        });

    if !app.committed_transcript.is_empty() || !app.interim_transcript.is_empty() || missing {
        return;
    }
    let elsewhere = app.active_target == DictationTarget::SystemWide;
    let (title, hint) = match app.dictation_state {
        DictationState::LoadingModel => ("Loading the voice model", ""),
        DictationState::Finalizing => ("Finishing the last words", ""),
        DictationState::Listening if elsewhere => {
            ("Listening", "Your words go to the app you have focused.")
        }
        DictationState::Listening => ("Listening", "Speak, and your words appear here."),
        DictationState::Idle => (
            "Nothing dictated yet",
            "Start dictation and speak. You can edit the text here.",
        ),
    };
    let center = page.center();
    let badge = center - Vec2::new(0.0, 58.0);
    let painter = ui.painter();
    painter.circle_filled(badge, 34.0, p.card);
    kit::paint_icon(painter, badge, 34.0, Icon::Waveform, p.accent);
    painter.text(center, Align2::CENTER_CENTER, title, kit::bold(kit::HEADING), p.ink);
    painter.text(
        center + Vec2::new(0.0, 26.0),
        Align2::CENTER_CENTER,
        hint,
        FontId::proportional(kit::BODY),
        p.soft,
    );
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
