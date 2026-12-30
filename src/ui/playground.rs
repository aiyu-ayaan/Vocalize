use super::{
    IconKind, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BASE, TYPE_SM, TYPE_XS, ThemeTokens, VocalizeApp,
    card_frame, draw_icon, paint_icon, pill_badge, section_header, styled_action_button,
};
use crate::models::ModelManager;
use crate::types::{DictationState, DictationTarget, ModelEngine, NavSection};
use egui::{
    Align, Color32, ComboBox, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2,
};

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    // Header row: title + model badge + language selector + dictation mode toggle
    ui.horizontal_wrapped(|ui| {
        section_header(
            ui,
            t,
            "Playground",
            "Speak naturally with local TinyASR or dictate directly into other apps.",
        );
    });

    ui.add_space(SPACE_MD);

    // Top control strip: active model badge, language dropdown, target mode toggle
    card_frame(t).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 8.0);

            // Active model badge
            let model_installed = app.is_active_model_installed();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Model").size(TYPE_XS).color(t.muted_fg));
                let (bg, fg, border) = if model_installed {
                    (t.muted_bg, t.fg, Some(t.border))
                } else {
                    (t.warning_bg, t.warning, Some(t.warning))
                };
                pill_badge(ui, &app.config.active_model_id, bg, fg, border);
            });

            ui.separator();

            // Language selector populated from active pack
            let languages: Vec<String> = app
                .active_model_info()
                .map(|m| m.languages.clone())
                .unwrap_or_else(|| vec!["en".to_string()]);

            let mut selected_lang = app.config.language.clone();
            let can_change = app.dictation_state == DictationState::Idle;

            ui.add_enabled_ui(can_change, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Language").size(TYPE_XS).color(t.muted_fg));
                    ComboBox::from_id_salt("playground_lang_select")
                        .width(104.0)
                        .selected_text(if app.config.auto_detect_language {
                            "Auto (LID)".to_string()
                        } else {
                            selected_lang.to_uppercase()
                        })
                        .show_ui(ui, |ui| {
                            if languages.len() > 1 && app.is_tinylid_installed() {
                                if ui
                                    .selectable_label(
                                        app.config.auto_detect_language,
                                        "Auto (TinyLID)",
                                    )
                                    .clicked()
                                {
                                    app.config.auto_detect_language = true;
                                    app.save_config();
                                }
                            }
                            for lang in &languages {
                                let is_sel = !app.config.auto_detect_language
                                    && selected_lang.eq_ignore_ascii_case(lang);
                                if ui.selectable_label(is_sel, lang.to_uppercase()).clicked() {
                                    selected_lang = lang.clone();
                                    app.config.auto_detect_language = false;
                                    app.config.language = lang.clone();
                                    app.save_config();
                                }
                            }
                        });
                });
            });

            ui.separator();

            // Dictation mode segmented toggle: Playground vs System-Wide
            ui.horizontal(|ui| {
                ui.label(RichText::new("Target").size(TYPE_XS).color(t.muted_fg));
                segmented_target_toggle(ui, t, &mut app.dictation_target);
            });
        });
    });

    ui.add_space(SPACE_MD);

    // Callout banner if active model or (for TinyASR) Silero VAD is missing
    let missing_asr = !app.is_active_model_installed();
    let needs_vad = app
        .active_model_info()
        .is_none_or(|m| m.engine == ModelEngine::TinyAsr);
    let missing_vad = needs_vad && !app.model_manager.is_vad_installed();
    if missing_asr || missing_vad {
        show_missing_model_callout(app, ui, t, missing_asr, missing_vad);
        ui.add_space(SPACE_MD);
    }

    // Main Recording Control + Live Waveform Card
    show_recorder_card(app, ui, t, missing_asr || missing_vad);

    ui.add_space(SPACE_MD);

    // Transcript Card (fills remaining vertical space)
    show_transcript_card(app, ui, t);
}

fn segmented_target_toggle(ui: &mut Ui, t: &ThemeTokens, target: &mut DictationTarget) {
    Frame::new()
        .fill(t.muted_bg)
        .stroke(Stroke::new(1.0_f32, t.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (val, label) in [
                    (DictationTarget::Playground, "Playground"),
                    (DictationTarget::SystemWide, "System-Wide"),
                ] {
                    let active = *target == val;
                    let fill = if active { t.card } else { Color32::TRANSPARENT };
                    let fg = if active { t.fg } else { t.muted_fg };
                    let stroke = if active {
                        Stroke::new(1.0_f32, t.border)
                    } else {
                        Stroke::NONE
                    };

                    let font = FontId::proportional(TYPE_XS);
                    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(galley.size().x + 20.0, 26.0),
                        Sense::click(),
                    );
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(6),
                        fill,
                        stroke,
                        StrokeKind::Inside,
                    );
                    ui.painter().galley(
                        Pos2::new(
                            rect.center().x - galley.size().x * 0.5,
                            rect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        fg,
                    );
                    if resp.clicked() {
                        *target = val;
                    }
                }
            });
        });
}

fn show_missing_model_callout(
    app: &mut VocalizeApp,
    ui: &mut Ui,
    t: &ThemeTokens,
    missing_asr: bool,
    missing_vad: bool,
) {
    let active_id = app.config.active_model_id.clone();
    let dl_asr = app.active_downloads.contains_key(&active_id);
    let dl_vad = app.active_downloads.contains_key("silero_vad");
    let downloading_any = dl_asr || dl_vad;

    Frame::new()
        .fill(t.recording_tint)
        .stroke(Stroke::new(1.0_f32, t.accent_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(SPACE_MD as i8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                draw_icon(ui, 20.0, IconKind::Alert, t.primary);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let title = match (missing_asr, missing_vad) {
                        (true, true) => format!(
                            "Download '{}' and Silero VAD to start dictating",
                            active_id
                        ),
                        (true, false) => format!("Active model '{}' is not installed", active_id),
                        (false, true) => {
                            "Silero VAD is required for voice activity detection".to_string()
                        }
                        (false, false) => String::new(),
                    };
                    ui.label(RichText::new(title).size(TYPE_SM).strong().color(t.fg));
                    ui.label(
                        RichText::new(
                            "Models run 100% locally on your CPU and are stored in ~/.local/share/vocalize/models/.",
                        )
                        .size(TYPE_XS)
                        .color(t.muted_fg),
                    );

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if downloading_any {
                            let label = if let Some(p) = app
                                .active_downloads
                                .get(&active_id)
                                .or_else(|| app.active_downloads.get("silero_vad"))
                            {
                                if p.decompressing {
                                    "Decompressing model...".to_string()
                                } else if let Some(total) = p.total_bytes.filter(|&b| b > 0) {
                                    let pct =
                                        ((p.downloaded_bytes as f64 / total as f64) * 100.0).min(100.0);
                                    format!("Downloading... {pct:.0}%")
                                } else {
                                    "Downloading...".to_string()
                                }
                            } else {
                                "Downloading...".to_string()
                            };
                            ui.spinner();
                            ui.label(RichText::new(label).size(TYPE_SM).strong().color(t.accent));
                        } else if styled_action_button(
                            ui,
                            Some(IconKind::Download),
                            "Download Required Models",
                            t.accent,
                            t.accent_hover,
                            t.on_accent,
                            None,
                            34.0,
                        )
                        .clicked()
                        {
                            if missing_asr {
                                if let Some(info) = app.active_model_info().cloned() {
                                    app.start_download(info);
                                }
                            } else if missing_vad {
                                app.start_download(ModelManager::vad_info());
                            }
                        }

                        if styled_action_button(
                            ui,
                            Some(IconKind::Models),
                            "Open Models",
                            t.card,
                            t.muted_bg,
                            t.fg,
                            Some(t.border),
                            34.0,
                        )
                        .clicked()
                        {
                            app.active_section = NavSection::Models;
                        }
                    });
                });
            });
        });
}

fn show_recorder_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens, models_missing: bool) {
    let is_listening = app.dictation_state == DictationState::Listening;
    let is_busy = matches!(
        app.dictation_state,
        DictationState::LoadingModel | DictationState::Finalizing
    );

    let frame = if is_listening {
        Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.5_f32, t.primary))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(SPACE_MD as i8))
    } else {
        card_frame(t)
    };

    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            // Prominent Record / Stop primary button
            let (btn_bg, btn_hover, icon, label) = match app.dictation_state {
                DictationState::Idle => (t.accent, t.accent_hover, IconKind::Mic, "Start Dictation"),
                DictationState::Listening => {
                    (t.primary, t.primary_hover, IconKind::Stop, "Stop Recording")
                }
                DictationState::LoadingModel => {
                    (t.muted_bg, t.muted_bg, IconKind::Mic, "Loading Model...")
                }
                DictationState::Finalizing => {
                    (t.muted_bg, t.muted_bg, IconKind::Stop, "Finalizing...")
                }
            };
            let btn_fg = if is_busy { t.muted_fg } else { Color32::WHITE };

            let resp = ui
                .add_enabled_ui(!is_busy && (!models_missing || is_listening), |ui| {
                    styled_action_button(
                        ui,
                        Some(icon),
                        label,
                        btn_bg,
                        btn_hover,
                        btn_fg,
                        None,
                        44.0,
                    )
                })
                .inner;

            // Pulsing halo around the record button while listening
            if is_listening {
                let pulse =
                    ((ui.ctx().input(|i| i.time) * 4.5).sin() as f32 * 0.5 + 0.5).clamp(0.0, 1.0);
                let halo = resp.rect.expand(2.5 + pulse * 3.0);
                ui.painter().rect_stroke(
                    halo,
                    CornerRadius::same(11),
                    Stroke::new(
                        2.0_f32,
                        Color32::from_rgba_unmultiplied(0xDC, 0x26, 0x26, (120.0 * (1.0 - pulse * 0.5)) as u8),
                    ),
                    StrokeKind::Outside,
                );
            }

            if resp.clicked() {
                if app.dictation_state == DictationState::Idle {
                    app.start_dictation(app.dictation_target);
                } else if app.dictation_state == DictationState::Listening {
                    app.stop_dictation();
                }
            }

            ui.add_space(SPACE_SM);

            // Shortcut hint pill + live status metadata
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    pill_badge(
                        ui,
                        &app.config.shortcut.display_label(),
                        t.muted_bg,
                        t.fg,
                        Some(t.border),
                    );
                    if let Some(ref lang) = app.detected_language {
                        pill_badge(
                            ui,
                            &format!("Detected: {}", lang.to_uppercase()),
                            t.success_bg,
                            t.success,
                            None,
                        );
                    }
                    if is_listening && app.active_target == DictationTarget::SystemWide {
                        pill_badge(
                            ui,
                            "System-Wide Active",
                            t.recording_tint,
                            t.primary,
                            Some(t.accent_border),
                        );
                    }
                });
                let hint = if app.dictation_target == DictationTarget::SystemWide {
                    "System-Wide mode types into whichever external window is focused."
                } else {
                    "Press the global shortcut anywhere to dictate into Chrome, editors, or terminals."
                };
                ui.label(RichText::new(hint).size(TYPE_XS).color(t.muted_fg));
            });
        });

        ui.add_space(SPACE_MD);

        // Live audio level visualizer bar
        let viz_height = 44.0;
        let (viz_rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), viz_height),
            Sense::hover(),
        );
        ui.painter().rect(
            viz_rect,
            CornerRadius::same(8),
            t.card_alt,
            Stroke::new(1.0_f32, t.border),
            StrokeKind::Inside,
        );

        let inner = viz_rect.shrink2(Vec2::new(12.0, 7.0));
        let bar_count = app.level_history.len().max(1);
        let slot_w = inner.width() / bar_count as f32;
        let bar_w = (slot_w * 0.58).clamp(2.5, 6.0);

        for (idx, &lvl) in app.level_history.iter().enumerate() {
            let x = inner.left() + idx as f32 * slot_w + slot_w * 0.5;
            let amp = if is_listening {
                lvl.max(0.08)
            } else {
                0.08
            };
            let h = (inner.height() * amp).max(3.0);
            let bar_rect = Rect::from_center_size(
                Pos2::new(x, inner.center().y),
                Vec2::new(bar_w, h),
            );
            let color = if is_listening {
                if lvl > 0.55 {
                    t.primary
                } else {
                    t.primary_hover
                }
            } else {
                t.border
            };
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), color);
        }
    });
}

fn show_transcript_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    let word_count = app.committed_transcript.split_whitespace().count();
    let char_count = app.committed_transcript.chars().count();

    card_frame(t).show(ui, |ui| {
        // Card header: title + word/char counts + Copy & Clear buttons
        ui.horizontal(|ui| {
            ui.label(RichText::new("Transcript").size(TYPE_BASE).strong().color(t.fg));
            ui.add_space(SPACE_XS);
            pill_badge(
                ui,
                &format!("{word_count} words · {char_count} chars"),
                t.muted_bg,
                t.muted_fg,
                None,
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let has_text = !app.committed_transcript.is_empty();
                if ui
                    .add_enabled_ui(has_text, |ui| {
                        styled_action_button(
                            ui,
                            Some(IconKind::Trash),
                            "Clear",
                            t.card_alt,
                            t.muted_bg,
                            if has_text { t.fg } else { t.muted_fg },
                            Some(t.border),
                            30.0,
                        )
                    })
                    .inner
                    .clicked()
                {
                    app.committed_transcript.clear();
                    app.interim_transcript.clear();
                }

                if ui
                    .add_enabled_ui(has_text, |ui| {
                        styled_action_button(
                            ui,
                            Some(IconKind::Copy),
                            "Copy",
                            t.card_alt,
                            t.muted_bg,
                            if has_text { t.fg } else { t.muted_fg },
                            Some(t.border),
                            30.0,
                        )
                    })
                    .inner
                    .clicked()
                {
                    ui.ctx().copy_text(app.committed_transcript.clone());
                    app.set_banner("Transcript copied to clipboard", false);
                }
            });
        });

        ui.add_space(SPACE_SM);

        // Editable committed transcript area
        let show_playground_live = app.active_target == DictationTarget::Playground
            && (!app.interim_transcript.is_empty()
                || app.dictation_state == DictationState::Listening);
        let interim_reserved = if show_playground_live {
            68.0
        } else {
            8.0
        };
        let editor_height = (ui.available_height() - interim_reserved).max(160.0);

        let editor_id = egui::Id::new("playground_transcript_editor");

        ScrollArea::vertical()
            .id_salt("playground_transcript_scroll")
            .max_height(editor_height)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                let output = TextEdit::multiline(&mut app.committed_transcript)
                    .id(editor_id)
                    .font(FontId::proportional(TYPE_BASE))
                    .frame(true)
                    .desired_width(ui.available_width())
                    .min_size(Vec2::new(ui.available_width(), editor_height))
                    .show(ui);

                if app.transcript_cursor_to_end {
                    let end = egui::text::CCursor::new(app.committed_transcript.chars().count());
                    let mut state = output.state;
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(end)));
                    state.store(ui.ctx(), editor_id);
                    app.transcript_cursor_to_end = false;
                }
            });

        // Distinct live streaming interim strip (Playground dictation only)
        if show_playground_live {
            ui.add_space(SPACE_SM);
            Frame::new()
                .fill(t.recording_tint)
                .stroke(Stroke::new(1.0_f32, t.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        paint_icon(ui.painter(), icon_rect, IconKind::Waveform, t.primary);
                        ui.label(
                            RichText::new("LIVE")
                                .size(TYPE_XS)
                                .strong()
                                .color(t.primary),
                        );
                        let interim_display = if app.interim_transcript.is_empty() {
                            "Listening for speech..."
                        } else {
                            app.interim_transcript.as_str()
                        };
                        ui.label(
                            RichText::new(interim_display)
                                .size(TYPE_SM)
                                .italics()
                                .color(if app.interim_transcript.is_empty() {
                                    t.muted_fg
                                } else {
                                    t.fg
                                }),
                        );
                    });
                });
        }
    });
}
