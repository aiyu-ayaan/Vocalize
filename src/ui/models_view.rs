use super::{
    IconKind, ModelFilter, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BASE, TYPE_SM, TYPE_XS, ThemeTokens,
    VocalizeApp, card_frame, draw_icon, paint_icon, pill_badge, section_header,
    styled_action_button,
};
use crate::models::ModelManager;
use crate::types::{ModelEngine, ModelInfo, ModelKind};
use egui::{
    Align, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2, ProgressBar, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2,
};

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    section_header(
        ui,
        t,
        "Models",
        "Download and manage TinyASR language packs and helper models from Hugging Face.",
    );

    ui.add_space(SPACE_MD);

    // Summary card
    let total_count = app.catalog.len();
    let installed_count = app
        .catalog
        .iter()
        .filter(|m| app.model_manager.is_installed(m))
        .count();
    let vad_installed = app.model_manager.is_vad_installed();
    let vad_downloading = app.active_downloads.contains_key("silero_vad");

    card_frame(t).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    RichText::new("Local Models Directory")
                        .size(TYPE_XS)
                        .color(t.muted_fg),
                );
                ui.label(
                    RichText::new(app.model_manager.models_dir().display().to_string())
                        .size(TYPE_SM)
                        .monospace()
                        .color(t.fg),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !vad_installed && !vad_downloading {
                    if styled_action_button(
                        ui,
                        Some(IconKind::Download),
                        "Download Silero VAD",
                        t.accent,
                        t.accent_hover,
                        t.on_accent,
                        None,
                        32.0,
                    )
                    .clicked()
                    {
                        app.start_download(ModelManager::vad_info());
                    }
                }

                if vad_installed {
                    pill_badge(ui, "Silero VAD Ready", t.success_bg, t.success, None);
                } else if vad_downloading {
                    pill_badge(ui, "Downloading VAD...", t.muted_bg, t.accent, Some(t.border));
                } else {
                    pill_badge(
                        ui,
                        "Silero VAD Required",
                        t.warning_bg,
                        t.warning,
                        Some(t.warning),
                    );
                }

                pill_badge(
                    ui,
                    &format!("{installed_count} / {total_count} Installed"),
                    t.muted_bg,
                    t.fg,
                    Some(t.border),
                );
            });
        });
    });

    ui.add_space(SPACE_MD);

    // Search + filter bar
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(SPACE_SM, SPACE_SM);

        // Search input box
        Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0_f32, t.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    draw_icon(ui, 15.0, IconKind::Search, t.muted_fg);
                    ui.add(
                        TextEdit::singleline(&mut app.model_search)
                            .desired_width(280.0)
                            .frame(false)
                            .hint_text("Search pack ID, name, or language (e.g. en, fr, zh)..."),
                    );
                    if !app.model_search.is_empty() {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        paint_icon(ui.painter(), rect.shrink(2.0), IconKind::Close, t.muted_fg);
                        if resp.clicked() {
                            app.model_search.clear();
                        }
                    }
                });
            });

        // Filter pills
        let filters = [
            (ModelFilter::All, "All"),
            (ModelFilter::Installed, "Installed"),
            (ModelFilter::AsrPacks, "ASR Packs"),
            (ModelFilter::Helpers, "Helpers"),
        ];

        for (filter, label) in filters {
            let active = app.model_filter == filter;
            let (bg, fg, border) = if active {
                (t.accent, t.on_accent, Stroke::NONE)
            } else {
                (t.card, t.fg, Stroke::new(1.0_f32, t.border))
            };
            let galley = ui
                .painter()
                .layout_no_wrap(label.to_string(), FontId::proportional(TYPE_XS), fg);
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(galley.size().x + 22.0, 32.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            ui.painter()
                .rect(rect, CornerRadius::same(8), bg, border, StrokeKind::Inside);
            ui.painter().galley(
                Pos2::new(
                    rect.center().x - galley.size().x * 0.5,
                    rect.center().y - galley.size().y * 0.5,
                ),
                galley,
                fg,
            );
            if resp.clicked() {
                app.model_filter = filter;
            }
        }
    });

    ui.add_space(SPACE_MD);

    // Filter catalog items
    let query = app.model_search.trim().to_ascii_lowercase();
    let filtered: Vec<ModelInfo> = app
        .catalog
        .iter()
        .filter(|m| {
            let matches_filter = match app.model_filter {
                ModelFilter::All => true,
                ModelFilter::Installed => app.model_manager.is_installed(m),
                ModelFilter::AsrPacks => m.kind == ModelKind::AsrPack,
                ModelFilter::Helpers => m.kind != ModelKind::AsrPack,
            };
            if !matches_filter {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            m.id.to_ascii_lowercase().contains(&query)
                || m.name.to_ascii_lowercase().contains(&query)
                || m.languages
                    .iter()
                    .any(|l| l.to_ascii_lowercase().contains(&query))
        })
        .cloned()
        .collect();

    // Deferred actions to avoid borrow conflicts while iterating
    let mut to_download: Option<ModelInfo> = None;
    let mut to_cancel: Option<String> = None;
    let mut to_use: Option<ModelInfo> = None;
    let mut to_delete: Option<ModelInfo> = None;

    ScrollArea::vertical()
        .id_salt("models_catalog_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = SPACE_SM;

            if filtered.is_empty() {
                card_frame(t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No models match your search or filter.")
                            .size(TYPE_SM)
                            .color(t.muted_fg),
                    );
                });
                return;
            }

            for info in &filtered {
                let installed = app.model_manager.is_installed(info);
                let is_active =
                    info.kind == ModelKind::AsrPack && app.config.active_model_id == info.id;
                let dl_state = app.active_downloads.get(&info.id).map(|p| {
                    let frac = p
                        .total_bytes
                        .filter(|&tb| tb > 0)
                        .map(|tb| (p.downloaded_bytes as f32 / tb as f32).clamp(0.0, 1.0))
                        .unwrap_or(0.0);
                    (frac, p.decompressing)
                });

                let row_frame = if is_active {
                    Frame::new()
                        .fill(t.card)
                        .stroke(Stroke::new(1.5_f32, t.accent))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(16, 12))
                } else {
                    Frame::new()
                        .fill(t.card)
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(16, 12))
                };

                row_frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        // Left: title, ID, language / role pills
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = SPACE_XS;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(&info.name)
                                        .size(TYPE_BASE)
                                        .strong()
                                        .color(t.fg),
                                );
                                ui.label(
                                    RichText::new(&info.id)
                                        .size(TYPE_XS)
                                        .monospace()
                                        .color(t.muted_fg),
                                );
                            });

                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if info.kind == ModelKind::AsrPack {
                                    let (eng_bg, eng_fg) = if info.engine == ModelEngine::TinyAsr {
                                        (t.muted_bg, t.muted_fg)
                                    } else {
                                        (t.success_bg, t.success)
                                    };
                                    pill_badge(ui, info.engine.display_badge(), eng_bg, eng_fg, None);
                                    if info.engine.supports_native_streaming() {
                                        pill_badge(
                                            ui,
                                            "Native Streaming",
                                            t.success_bg,
                                            t.success,
                                            None,
                                        );
                                    } else {
                                        pill_badge(
                                            ui,
                                            "Chunked Streaming",
                                            t.muted_bg,
                                            t.muted_fg,
                                            Some(t.border),
                                        );
                                    }
                                }
                                if info.languages.is_empty() {
                                    let role = match info.kind {
                                        ModelKind::Vad => "VAD · Required for TinyASR",
                                        ModelKind::Lid => "LID · Auto-Detect",
                                        ModelKind::Paragraph => "Paragraph Formatter",
                                        ModelKind::AsrPack => "ASR",
                                    };
                                    pill_badge(ui, role, t.muted_bg, t.muted_fg, None);
                                } else if info.languages.len() > 8 {
                                    pill_badge(
                                        ui,
                                        &format!("{} languages", info.languages.len()),
                                        t.muted_bg,
                                        t.fg,
                                        Some(t.border),
                                    );
                                } else {
                                    for lang in &info.languages {
                                        pill_badge(
                                            ui,
                                            &lang.to_uppercase(),
                                            t.muted_bg,
                                            t.fg,
                                            Some(t.border),
                                        );
                                    }
                                }
                                ui.label(
                                    RichText::new(format!("{:.1} MB", info.size_mb()))
                                        .size(TYPE_XS)
                                        .color(t.muted_fg),
                                );
                            });
                        });

                        // Right: status badge + action buttons
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_SM;

                            if let Some((frac, decompressing)) = dl_state {
                                if styled_action_button(
                                    ui,
                                    Some(IconKind::Close),
                                    "Cancel",
                                    t.card_alt,
                                    t.danger_bg,
                                    t.primary,
                                    Some(t.accent_border),
                                    30.0,
                                )
                                .clicked()
                                {
                                    to_cancel = Some(info.id.clone());
                                }

                                let status_txt = if decompressing {
                                    "Decompressing...".to_string()
                                } else {
                                    format!("{:.0}%", frac * 100.0)
                                };
                                ui.add(
                                    ProgressBar::new(if decompressing { 1.0 } else { frac })
                                        .desired_width(130.0)
                                        .text(status_txt),
                                );
                            } else if installed {
                                if styled_action_button(
                                    ui,
                                    Some(IconKind::Trash),
                                    "Delete",
                                    t.card_alt,
                                    t.danger_bg,
                                    t.primary,
                                    Some(t.border),
                                    30.0,
                                )
                                .clicked()
                                {
                                    to_delete = Some(info.clone());
                                }

                                if info.kind == ModelKind::AsrPack && !is_active {
                                    if styled_action_button(
                                        ui,
                                        Some(IconKind::Check),
                                        "Use",
                                        t.accent,
                                        t.accent_hover,
                                        t.on_accent,
                                        None,
                                        30.0,
                                    )
                                    .clicked()
                                    {
                                        to_use = Some(info.clone());
                                    }
                                }

                                if is_active {
                                    pill_badge(ui, "Active", t.accent, t.on_accent, None);
                                } else {
                                    pill_badge(ui, "Installed", t.success_bg, t.success, None);
                                }
                            } else {
                                if styled_action_button(
                                    ui,
                                    Some(IconKind::Download),
                                    "Download",
                                    t.card_alt,
                                    t.muted_bg,
                                    t.fg,
                                    Some(t.border),
                                    30.0,
                                )
                                .clicked()
                                {
                                    to_download = Some(info.clone());
                                }

                                pill_badge(
                                    ui,
                                    "Not installed",
                                    t.muted_bg,
                                    t.muted_fg,
                                    None,
                                );
                            }
                        });
                    });
                });
            }
        });

    if let Some(info) = to_download {
        app.start_download(info);
    }
    if let Some(id) = to_cancel {
        app.cancel_download(&id);
    }
    if let Some(info) = to_use {
        app.select_active_model(&info);
    }
    if let Some(info) = to_delete {
        match app.model_manager.delete_model(&info) {
            Ok(()) => app.set_banner(format!("Deleted '{}'", info.id), false),
            Err(err) => app.set_banner(format!("Failed to delete '{}': {err}", info.id), true),
        }
    }
}
