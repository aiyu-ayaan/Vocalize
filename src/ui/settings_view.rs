use super::{
    IconKind, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BASE, TYPE_SM, TYPE_XS, ThemeTokens, VocalizeApp,
    card_frame, draw_icon, pill_badge, section_header, styled_action_button,
};
use crate::hotkey;
use crate::models::ModelManager;
use crate::types::{HotkeyMode, InjectionMode, ThemePreference};
use egui::{
    Align, ComboBox, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Slider, Stroke, Ui,
};

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    section_header(
        ui,
        t,
        "Settings",
        "Configure global shortcuts, system-wide text injection, audio input, and diagnostics.",
    );

    ui.add_space(SPACE_MD);

    ScrollArea::vertical()
        .id_salt("settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = SPACE_MD;

            show_shortcut_card(app, ui, t);
            show_injection_card(app, ui, t);
            show_audio_engine_card(app, ui, t);
            show_appearance_card(app, ui, t);
            show_diagnostics_card(app, ui, t);
        });
}

fn show_shortcut_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    let mut changed = false;

    card_frame(t).show(ui, |ui| {
        ui.set_width(ui.available_width());

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Global Shortcut")
                    .size(TYPE_BASE)
                    .strong()
                    .color(t.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                pill_badge(
                    ui,
                    &app.config.shortcut.display_label(),
                    t.muted_bg,
                    t.fg,
                    Some(t.border),
                );
            });
        });

        ui.add_space(SPACE_SM);

        if ui
            .checkbox(
                &mut app.config.global_shortcut_enabled,
                "Enable system-wide voice typing shortcut",
            )
            .changed()
        {
            changed = true;
        }

        ui.add_space(SPACE_XS);

        // Modifiers + trigger key dropdown
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new("Modifiers:").size(TYPE_SM).color(t.muted_fg));
            if ui.checkbox(&mut app.config.shortcut.ctrl, "Ctrl").changed() {
                changed = true;
            }
            if ui.checkbox(&mut app.config.shortcut.alt, "Alt").changed() {
                changed = true;
            }
            if ui
                .checkbox(&mut app.config.shortcut.shift, "Shift")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut app.config.shortcut.super_key, "Super")
                .changed()
            {
                changed = true;
            }

            ui.separator();

            ui.label(RichText::new("Trigger key:").size(TYPE_SM).color(t.muted_fg));
            ComboBox::from_id_salt("settings_trigger_key")
                .width(120.0)
                .selected_text(&app.config.shortcut.key)
                .show_ui(ui, |ui| {
                    for &key_name in hotkey::supported_key_names() {
                        if ui
                            .selectable_value(
                                &mut app.config.shortcut.key,
                                key_name.to_string(),
                                key_name,
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });

        ui.add_space(SPACE_SM);

        // Hotkey mode: Toggle vs Push-to-Talk
        ui.horizontal(|ui| {
            ui.label(RichText::new("Hotkey Mode:").size(TYPE_SM).color(t.muted_fg));
            if ui
                .radio_value(
                    &mut app.config.hotkey_mode,
                    HotkeyMode::Toggle,
                    "Toggle (press to start / stop)",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .radio_value(
                    &mut app.config.hotkey_mode,
                    HotkeyMode::PushToTalk,
                    "Push-to-Talk (hold while speaking)",
                )
                .changed()
            {
                changed = true;
            }
        });

        if let Some(ref warn) = app.hotkey_warning {
            ui.add_space(SPACE_SM);
            Frame::new()
                .fill(t.warning_bg)
                .stroke(Stroke::new(1.0_f32, t.warning))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        draw_icon(ui, 15.0, IconKind::Alert, t.warning);
                        ui.label(RichText::new(warn).size(TYPE_XS).color(t.warning));
                    });
                });
        }
    });

    if changed {
        app.sync_hotkey_config();
        app.save_config();
    }
}

fn show_injection_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    let mut changed = false;

    card_frame(t).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Text Injection")
                .size(TYPE_BASE)
                .strong()
                .color(t.fg),
        );
        ui.add_space(SPACE_SM);

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if ui
                .radio_value(
                    &mut app.config.injection_mode,
                    InjectionMode::SmartAuto,
                    "Smart Auto — direct uinput for ASCII, clipboard paste for Unicode",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .radio_value(
                    &mut app.config.injection_mode,
                    InjectionMode::ClipboardPaste,
                    "Clipboard Paste — copy via wl-copy / xclip and paste with Ctrl+V",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .radio_value(
                    &mut app.config.injection_mode,
                    InjectionMode::DirectUinput,
                    "Direct uinput — type every ASCII character via virtual keyboard",
                )
                .changed()
            {
                changed = true;
            }
        });

        ui.add_space(SPACE_SM);

        if ui
            .checkbox(
                &mut app.config.trailing_space,
                "Append trailing space after each committed phrase",
            )
            .changed()
        {
            changed = true;
        }

        ui.add_space(SPACE_SM);

        // Quick Test Voice Typing tip
        Frame::new()
            .fill(t.card_alt)
            .stroke(Stroke::new(1.0_f32, t.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Test Voice Typing")
                        .size(TYPE_XS)
                        .strong()
                        .color(t.fg),
                );
                ui.label(
                    RichText::new(format!(
                        "Focus any text box in Google Chrome, an editor, or a terminal, then press {} to dictate directly into it.",
                        app.config.shortcut.display_label()
                    ))
                    .size(TYPE_XS)
                    .color(t.muted_fg),
                );
            });
    });

    if changed {
        app.save_config();
    }
}

fn show_audio_engine_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    let mut changed = false;
    let mut download_lid = false;
    let mut refresh_mics = false;

    card_frame(t).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Audio & Engine")
                .size(TYPE_BASE)
                .strong()
                .color(t.fg),
        );
        ui.add_space(SPACE_SM);

        // Microphone selector + Refresh button
        let current_mic_label = app
            .config
            .input_device
            .as_deref()
            .and_then(|name| {
                app.input_devices
                    .iter()
                    .find(|d| d.name == name)
                    .map(|d| d.description.clone())
                    .or_else(|| Some(name.to_string()))
            })
            .unwrap_or_else(|| "System Default Microphone".to_string());

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Microphone:").size(TYPE_SM).color(t.muted_fg));
            ComboBox::from_id_salt("settings_mic_select")
                .width(300.0)
                .selected_text(&current_mic_label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            app.config.input_device.is_none(),
                            "System Default Microphone",
                        )
                        .clicked()
                    {
                        app.config.input_device = None;
                        changed = true;
                    }
                    for dev in &app.input_devices {
                        let selected = app.config.input_device.as_deref() == Some(dev.name.as_str());
                        if ui.selectable_label(selected, &dev.description).clicked() {
                            app.config.input_device = Some(dev.name.clone());
                            changed = true;
                        }
                    }
                });

            if styled_action_button(
                ui,
                Some(IconKind::Refresh),
                "Refresh",
                t.card_alt,
                t.muted_bg,
                t.fg,
                Some(t.border),
                30.0,
            )
            .clicked()
            {
                refresh_mics = true;
            }
        });

        ui.add_space(SPACE_SM);

        // TinyLID auto-detect toggle + installation status
        let lid_installed = app.is_tinylid_installed();
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(
                    &mut app.config.auto_detect_language,
                    "Auto-detect spoken language via TinyLID",
                )
                .changed()
            {
                changed = true;
            }

            if lid_installed {
                pill_badge(ui, "TinyLID Installed", t.success_bg, t.success, None);
            } else if app.active_downloads.contains_key("tinylid") {
                pill_badge(ui, "Downloading TinyLID...", t.muted_bg, t.accent, None);
            } else {
                pill_badge(ui, "TinyLID Not Installed", t.warning_bg, t.warning, None);
                if styled_action_button(
                    ui,
                    Some(IconKind::Download),
                    "Download TinyLID",
                    t.card_alt,
                    t.muted_bg,
                    t.fg,
                    Some(t.border),
                    26.0,
                )
                .clicked()
                {
                    download_lid = true;
                }
            }
        });

        ui.add_space(SPACE_SM);

        // CPU threads slider
        ui.horizontal(|ui| {
            ui.label(RichText::new("CPU Threads:").size(TYPE_SM).color(t.muted_fg));
            let mut threads_u32 = app.config.threads as u32;
            let slider = Slider::new(&mut threads_u32, 0..=16)
                .custom_formatter(|v, _| {
                    if v as u32 == 0 {
                        "Auto".to_string()
                    } else {
                        format!("{}", v as u32)
                    }
                });
            if ui.add(slider).changed() {
                app.config.threads = threads_u32 as usize;
                changed = true;
            }
        });

        ui.add_space(SPACE_XS);

        // Beam width selector
        ui.horizontal(|ui| {
            ui.label(RichText::new("Beam Width:").size(TYPE_SM).color(t.muted_fg));
            if ui
                .radio_value(&mut app.config.beam_width, 1, "1 (Fast Greedy)")
                .changed()
            {
                changed = true;
            }
            if ui
                .radio_value(&mut app.config.beam_width, 4, "4 (Balanced Default)")
                .changed()
            {
                changed = true;
            }
        });
    });

    if refresh_mics {
        app.refresh_devices();
        app.set_banner(
            format!("Detected {} microphone(s)", app.input_devices.len()),
            false,
        );
    }
    if download_lid {
        if let Some(lid) = ModelManager::find_by_id("tinylid") {
            app.start_download(lid);
        }
    }
    if changed {
        app.save_config();
    }
}

fn show_appearance_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    let mut bg_changed = false;

    card_frame(t).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new("Appearance & Background")
                        .size(TYPE_BASE)
                        .strong()
                        .color(t.fg),
                );
                ui.label(
                    RichText::new(
                        "Auto follows your system theme (GNOME, KDE, Wayland, X11, Windows).",
                    )
                    .size(TYPE_XS)
                    .color(t.muted_fg),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (pref, label, icon) in [
                    (ThemePreference::Light, "Light", Some(IconKind::Sun)),
                    (ThemePreference::Dark, "Dark", Some(IconKind::Moon)),
                    (ThemePreference::Auto, "Auto", None),
                ] {
                    let active = app.config.theme == pref;
                    let bg = if active { t.accent } else { t.card_alt };
                    let hover = if active { t.accent_hover } else { t.muted_bg };
                    let fg = if active { t.on_accent } else { t.fg };
                    let border = if active { None } else { Some(t.border) };
                    if styled_action_button(ui, icon, label, bg, hover, fg, border, 32.0).clicked()
                    {
                        app.set_theme_preference(ui.ctx(), pref);
                    }
                }
            });
        });

        ui.add_space(SPACE_SM);
        if ui
            .checkbox(
                &mut app.config.run_in_background,
                "Keep running in background when closing the window (keeps global shortcut active)",
            )
            .changed()
        {
            bg_changed = true;
        }
        ui.label(
            RichText::new(
                "Tip: Run `./run.sh --background` to start Vocalize headless with no window.",
            )
            .size(TYPE_XS)
            .color(t.muted_fg),
        );
    });

    if bg_changed {
        app.save_config();
    }
}

fn show_diagnostics_card(app: &mut VocalizeApp, ui: &mut Ui, t: &ThemeTokens) {
    let mut refresh = false;

    card_frame(t).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("System Diagnostics")
                    .size(TYPE_BASE)
                    .strong()
                    .color(t.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if styled_action_button(
                    ui,
                    Some(IconKind::Refresh),
                    "Re-check",
                    t.card_alt,
                    t.muted_bg,
                    t.fg,
                    Some(t.border),
                    28.0,
                )
                .clicked()
                {
                    refresh = true;
                }
            });
        });

        ui.add_space(SPACE_SM);

        let d = &app.diagnostics;
        let audio_ok = !d.audio_backend.to_ascii_lowercase().starts_with("none");
        let clip_ok = !d.clipboard_tool.to_ascii_lowercase().starts_with("none");

        diagnostic_row(ui, t, "evdev (Global Hotkeys)", d.evdev_accessible, &d.evdev_detail);
        ui.add_space(6.0);
        diagnostic_row(ui, t, "uinput (Virtual Keyboard)", d.uinput_accessible, &d.uinput_detail);
        ui.add_space(6.0);
        diagnostic_row(ui, t, "Audio Capture Backend", audio_ok, &d.audio_backend);
        ui.add_space(6.0);
        diagnostic_row(ui, t, "Clipboard Tool", clip_ok, &d.clipboard_tool);
    });

    if refresh {
        app.refresh_diagnostics();
        app.set_banner("System diagnostics updated", false);
    }
}

fn diagnostic_row(ui: &mut Ui, t: &ThemeTokens, title: &str, ok: bool, detail: &str) {
    Frame::new()
        .fill(t.card_alt)
        .stroke(Stroke::new(1.0_f32, t.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon, color) = if ok {
                    (IconKind::Check, t.success)
                } else {
                    (IconKind::Alert, t.primary)
                };
                draw_icon(ui, 15.0, icon, color);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).size(TYPE_SM).strong().color(t.fg));
                        pill_badge(
                            ui,
                            if ok { "OK" } else { "Action Needed" },
                            if ok { t.success_bg } else { t.danger_bg },
                            color,
                            None,
                        );
                    });
                    ui.label(RichText::new(detail).size(TYPE_XS).color(t.muted_fg));
                });
            });
        });
}
