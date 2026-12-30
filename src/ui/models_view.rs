use super::kit::{self, Icon, Palette, Tone};
use super::{ModelFilter, VocalizeApp};
use crate::models::ModelManager;
use crate::types::{ModelEngine, ModelInfo, ModelKind};
use egui::{Align, Layout, Margin, RichText, ScrollArea, TextEdit, Ui, Vec2};

enum Action {
    Download(ModelInfo),
    Cancel(String),
    Use(ModelInfo),
    Delete(ModelInfo),
}

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let mut action = None;

    kit::title(ui, p, "Models");
    ui.add_space(12.0);

    ui.horizontal_wrapped(|ui| {
        let search = TextEdit::singleline(&mut app.model_search)
            .desired_width(270.0)
            .margin(Margin { left: 36, right: 10, top: 8, bottom: 8 })
            .hint_text(RichText::new("Find a language or model").color(p.soft));
        let field = ui.add(search).rect;
        let at = field.left_center() - Vec2::new(17.0, 0.0);
        kit::paint_icon(ui.painter(), at, 17.0, Icon::Search, p.soft);
        kit::choice(
            ui,
            p,
            &mut app.model_filter,
            &[
                (ModelFilter::All, "All"),
                (ModelFilter::Installed, "Installed"),
                (ModelFilter::AsrPacks, "Voice models"),
                (ModelFilter::Helpers, "Helpers"),
            ],
        );
        if !app.model_search.is_empty()
            && kit::button(ui, p, Tone::Plain, None, "Clear search").clicked()
        {
            app.model_search.clear();
        }
    });

    if !app.model_manager.is_vad_installed() && !app.active_downloads.contains_key("silero_vad") {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            kit::icon(ui, 16.0, Icon::Alert, p.warn);
            ui.label(
                RichText::new("TinyASR models also need the speech detector (Silero VAD).")
                    .color(p.warn),
            );
            if kit::button(ui, p, Tone::Primary, None, "Download speech detector").clicked() {
                action = Some(Action::Download(ModelManager::vad_info()));
            }
        });
    }
    ui.add_space(12.0);

    let query = app.model_search.trim().to_lowercase();
    let (installed, available): (Vec<&ModelInfo>, Vec<&ModelInfo>) = app
        .catalog
        .iter()
        .filter(|m| match app.model_filter {
            ModelFilter::All | ModelFilter::Installed => true,
            ModelFilter::AsrPacks => m.kind == ModelKind::AsrPack,
            ModelFilter::Helpers => m.kind != ModelKind::AsrPack,
        })
        .filter(|m| {
            query.is_empty()
                || m.id.to_lowercase().contains(&query)
                || m.name.to_lowercase().contains(&query)
                || m.languages.iter().any(|l| l.to_lowercase().contains(&query))
        })
        .partition(|m| app.model_manager.is_installed(m));
    let available = if app.model_filter == ModelFilter::Installed {
        Vec::new()
    } else {
        available
    };

    ScrollArea::vertical()
        .id_salt("models_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Room for the scroll bar beside the buttons.
            ui.set_max_width(ui.available_width() - 14.0);
            if installed.is_empty() && available.is_empty() {
                ui.add_space(16.0);
                if query.is_empty() {
                    kit::heading(ui, p, "No models on this computer yet");
                    ui.label(kit::soft("Show all models and download one for your language.", p));
                } else {
                    kit::heading(ui, p, "Nothing matches your search");
                    ui.label(kit::soft("Try a language such as Hindi, or its code, hi.", p));
                }
                return;
            }
            for (title, models) in [("On this computer", &installed), ("To download", &available)] {
                if models.is_empty() {
                    continue;
                }
                kit::heading(ui, p, title);
                if title == "On this computer" {
                    ui.label(kit::soft(app.model_manager.models_dir().display().to_string(), p));
                }
                ui.add_space(4.0);
                kit::card(p).show(ui, |ui| {
                    for (i, info) in models.iter().enumerate() {
                        if i > 0 {
                            kit::rule(ui, p);
                        }
                        show_model(app, ui, p, info, title == "On this computer", &mut action);
                    }
                });
                ui.add_space(24.0);
            }
        });

    match action {
        Some(Action::Download(info)) => app.start_download(info),
        Some(Action::Cancel(id)) => app.cancel_download(&id),
        Some(Action::Use(info)) => app.select_active_model(&info),
        Some(Action::Delete(info)) => match app.model_manager.delete_model(&info) {
            Ok(()) => app.set_banner(format!("Deleted {}", split_name(&info).0), false),
            Err(err) => app.set_banner(
                format!("Could not delete {}: {err}", split_name(&info).0),
                true,
            ),
        },
        None => {}
    }
}

/// Catalog names carry their facts in brackets: "Moonshine Base (ONNX · MIT · Fast English)".
pub(crate) fn split_name(info: &ModelInfo) -> (&str, Option<String>) {
    match info.name.split_once(" (") {
        // "Chinese (Mandarin)" names the language itself, so only models with facts are split.
        Some((title, facts)) if info.engine != ModelEngine::TinyAsr => {
            (title, Some(facts.trim_end_matches(')').replace(" · ", ", ")))
        }
        _ => (&info.name, None),
    }
}

fn describe(info: &ModelInfo) -> String {
    let purpose = match info.kind {
        ModelKind::AsrPack if info.engine.supports_native_streaming() => {
            "TinyASR, writes while you speak"
        }
        ModelKind::AsrPack => "Writes in phrases, at short pauses",
        ModelKind::Vad => "Notices when you start and stop talking. TinyASR models need it",
        ModelKind::Lid => "Recognises which language you speak",
        ModelKind::Paragraph => "Splits long dictation into paragraphs",
    };
    let facts = split_name(info).1.map_or(String::new(), |f| format!("{f}. "));
    format!("{facts}{purpose}. {:.0} MB", info.size_mb().max(1.0))
}

fn show_model(
    app: &VocalizeApp,
    ui: &mut Ui,
    p: &Palette,
    info: &ModelInfo,
    installed: bool,
    action: &mut Option<Action>,
) {
    let is_voice = info.kind == ModelKind::AsrPack;
    let in_use = is_voice && app.config.active_model_id == info.id;

    ui.push_id(&info.id, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(6.0);
        let size = Vec2::new(ui.available_width(), 44.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            // The buttons come first so that long names wrap instead of pushing them out.
            if let Some(progress) = app.active_downloads.get(&info.id) {
                if kit::button(ui, p, Tone::Plain, None, "Cancel").clicked() {
                    *action = Some(Action::Cancel(info.id.clone()));
                }
                ui.allocate_ui_with_layout(
                    Vec2::new(200.0, 34.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        kit::progress(ui, p, progress.fraction(), progress.decompressing, 130.0)
                    },
                );
            } else if installed {
                if kit::button(ui, p, Tone::Danger, None, "Delete").clicked() {
                    *action = Some(Action::Delete(info.clone()));
                }
                if in_use {
                    ui.label(RichText::new("In use").font(kit::bold(kit::BODY)).color(p.accent));
                    kit::icon(ui, 18.0, Icon::Check, p.accent);
                } else if is_voice && kit::button(ui, p, Tone::Primary, None, "Use").clicked() {
                    *action = Some(Action::Use(info.clone()));
                }
            } else if kit::button(ui, p, Tone::Plain, Some(Icon::Download), "Download")
                .clicked()
            {
                *action = Some(Action::Download(info.clone()));
            }

            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new(split_name(info).0).font(kit::bold(kit::BODY)).color(p.ink))
                    .on_hover_text(&info.id);
                ui.label(kit::soft(describe(info), p));
            });
        });
        ui.add_space(6.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_facts_are_split_from_the_name() {
        let moonshine = ModelManager::find_by_id("moonshine-base").unwrap();
        assert_eq!(
            split_name(&moonshine),
            ("Moonshine Base", Some("ONNX, MIT, Fast English".to_owned()))
        );
        let zh = ModelManager::find_by_id("zh").unwrap();
        assert_eq!(split_name(&zh), ("Chinese (Mandarin)", None));
    }
}
