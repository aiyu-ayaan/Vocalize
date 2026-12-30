use super::{
    IconKind, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BASE, TYPE_LG, TYPE_SM, TYPE_XS, ThemeTokens,
    VocalizeApp, card_frame, draw_icon, pill_badge, section_header, styled_action_button,
};
use crate::hotkey;
use crate::models::ModelManager;
use crate::types::{HotkeyMode, InjectionMode, ShortcutConfig, ThemePreference};
use egui::{
    Align, ComboBox, CornerRadius, Event, Frame, Id, Key, Layout, Margin, Modal, RichText,
    ScrollArea, Slider, Stroke, Ui, Vec2,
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
    let mut open_capture = false;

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
                if styled_action_button(
                    ui,
                    Some(IconKind::Keyboard),
                    "Map Shortcut",
                    t.accent,
                    t.accent_hover,
                    t.on_accent,
                    None,
                    30.0,
                )
                .on_hover_text("Open a pop-up window to press and map your own key combination")
                .clicked()
                {
                    open_capture = true;
                }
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

    if open_capture {
        app.open_shortcut_capture();
    }
    if changed {
        app.sync_hotkey_config();
        app.save_config();
    }
}

/// Maps an `egui::Key` pressed inside the shortcut capture modal to a canonical key name
/// accepted by both Linux `evdev` (`hotkey::parse_key_name`) and Windows `parse_vk`.
pub(crate) fn egui_key_to_name(key: Key) -> Option<&'static str> {
    match key {
        Key::Space => Some("Space"),
        Key::A => Some("A"),
        Key::B => Some("B"),
        Key::C => Some("C"),
        Key::D => Some("D"),
        Key::E => Some("E"),
        Key::F => Some("F"),
        Key::G => Some("G"),
        Key::H => Some("H"),
        Key::I => Some("I"),
        Key::J => Some("J"),
        Key::K => Some("K"),
        Key::L => Some("L"),
        Key::M => Some("M"),
        Key::N => Some("N"),
        Key::O => Some("O"),
        Key::P => Some("P"),
        Key::Q => Some("Q"),
        Key::R => Some("R"),
        Key::S => Some("S"),
        Key::T => Some("T"),
        Key::U => Some("U"),
        Key::V => Some("V"),
        Key::W => Some("W"),
        Key::X => Some("X"),
        Key::Y => Some("Y"),
        Key::Z => Some("Z"),
        Key::Num0 => Some("0"),
        Key::Num1 => Some("1"),
        Key::Num2 => Some("2"),
        Key::Num3 => Some("3"),
        Key::Num4 => Some("4"),
        Key::Num5 => Some("5"),
        Key::Num6 => Some("6"),
        Key::Num7 => Some("7"),
        Key::Num8 => Some("8"),
        Key::Num9 => Some("9"),
        Key::F1 => Some("F1"),
        Key::F2 => Some("F2"),
        Key::F3 => Some("F3"),
        Key::F4 => Some("F4"),
        Key::F5 => Some("F5"),
        Key::F6 => Some("F6"),
        Key::F7 => Some("F7"),
        Key::F8 => Some("F8"),
        Key::F9 => Some("F9"),
        Key::F10 => Some("F10"),
        Key::F11 => Some("F11"),
        Key::F12 => Some("F12"),
        Key::Tab => Some("Tab"),
        Key::Enter => Some("Enter"),
        Key::Backspace => Some("Backspace"),
        Key::Insert => Some("Insert"),
        Key::Delete => Some("Delete"),
        Key::Escape => Some("Escape"),
        Key::Home => Some("Home"),
        Key::End => Some("End"),
        Key::PageUp => Some("PageUp"),
        Key::PageDown => Some("PageDown"),
        Key::ArrowUp => Some("ArrowUp"),
        Key::ArrowDown => Some("ArrowDown"),
        Key::ArrowLeft => Some("ArrowLeft"),
        Key::ArrowRight => Some("ArrowRight"),
        Key::Backtick => Some("Grave"),
        Key::Minus => Some("Minus"),
        Key::Equals => Some("Equal"),
        Key::OpenBracket => Some("LeftBrace"),
        Key::CloseBracket => Some("RightBrace"),
        Key::Backslash => Some("Backslash"),
        Key::Semicolon => Some("Semicolon"),
        Key::Quote => Some("Apostrophe"),
        Key::Comma => Some("Comma"),
        Key::Period => Some("Dot"),
        Key::Slash => Some("Slash"),
        _ => None,
    }
}

/// Returns true when a shortcut has no modifiers and uses a regular typing key.
fn is_unmodified_typing_key(sc: &ShortcutConfig) -> bool {
    if sc.ctrl || sc.alt || sc.shift || sc.super_key {
        return false;
    }
    let k = sc.key.as_str();
    let is_function_or_special = (k.starts_with('F') && k.len() >= 2 && k[1..].chars().all(|c| c.is_ascii_digit()))
        || matches!(
            k,
            "Insert" | "Pause" | "ScrollLock" | "Home" | "End" | "PageUp" | "PageDown"
        );
    !is_function_or_special
}

/// Renders the interactive pop-up modal that lets the user press a keyboard combination
/// to manually map their global shortcut.
pub(crate) fn show_shortcut_capture_modal(
    app: &mut VocalizeApp,
    ctx: &egui::Context,
    t: &ThemeTokens,
) {
    let Some(mut state) = app.shortcut_capture.clone() else {
        return;
    };

    let mut should_cancel = false;
    let mut should_save = false;

    // Inspect keyboard events while the modal is open
    let live_modifiers = ctx.input(|i| {
        for ev in &i.events {
            if let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = ev
            {
                let any_mod = modifiers.ctrl || modifiers.alt || modifiers.shift || state.super_key;
                if *key == Key::Escape && !any_mod {
                    should_cancel = true;
                    break;
                }
                if let Some(key_name) = egui_key_to_name(*key) {
                    state.captured = Some(ShortcutConfig {
                        ctrl: modifiers.ctrl,
                        alt: modifiers.alt,
                        shift: modifiers.shift,
                        super_key: state.super_key,
                        key: key_name.to_string(),
                    });
                }
            }
        }
        i.modifiers
    });

    if should_cancel {
        app.close_shortcut_capture();
        return;
    }

    let modal_resp = Modal::new(Id::new("shortcut_capture_modal"))
        .frame(
            Frame::new()
                .fill(t.card)
                .stroke(Stroke::new(1.0_f32, t.border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(420.0);

            // Header
            ui.horizontal(|ui| {
                draw_icon(ui, 18.0, IconKind::Keyboard, t.accent);
                ui.label(
                    RichText::new("Map Global Shortcut")
                        .size(TYPE_LG)
                        .strong()
                        .color(t.fg),
                );
            });

            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new("Press any key combination on your keyboard. Press Esc to cancel.")
                    .size(TYPE_SM)
                    .color(t.muted_fg),
            );

            ui.add_space(SPACE_MD);

            // Key capture display box
            let has_captured = state.captured.is_some();
            let box_stroke = if has_captured {
                Stroke::new(1.5_f32, t.accent)
            } else {
                Stroke::new(1.2_f32, t.border)
            };

            Frame::new()
                .fill(t.card_alt)
                .stroke(box_stroke)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(16, 22))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        if let Some(ref sc) = state.captured {
                            ui.label(
                                RichText::new(sc.display_label())
                                    .size(20.0)
                                    .monospace()
                                    .strong()
                                    .color(t.fg),
                            );
                            ui.add_space(SPACE_XS);
                            ui.label(
                                RichText::new("Press another key combo to replace, or click Save.")
                                    .size(TYPE_XS)
                                    .color(t.muted_fg),
                            );
                        } else {
                            let mut held = Vec::new();
                            if live_modifiers.ctrl {
                                held.push("Ctrl");
                            }
                            if live_modifiers.alt {
                                held.push("Alt");
                            }
                            if live_modifiers.shift {
                                held.push("Shift");
                            }
                            if state.super_key {
                                held.push("Super");
                            }

                            if held.is_empty() {
                                ui.label(
                                    RichText::new("Waiting for key press...")
                                        .size(TYPE_BASE)
                                        .strong()
                                        .color(t.muted_fg),
                                );
                            } else {
                                ui.label(
                                    RichText::new(format!("{} + ...", held.join(" + ")))
                                        .size(20.0)
                                        .monospace()
                                        .strong()
                                        .color(t.accent),
                                );
                            }
                            ui.add_space(SPACE_XS);
                            ui.label(
                                RichText::new(format!(
                                    "Current: {}",
                                    app.config.shortcut.display_label()
                                ))
                                .size(TYPE_XS)
                                .color(t.muted_fg),
                            );
                        }
                    });
                });

            ui.add_space(SPACE_SM);

            // Optional Super modifier toggle (desktop compositors often intercept Super)
            if ui
                .checkbox(
                    &mut state.super_key,
                    "Include Super key (for desktops that intercept Super)",
                )
                .changed()
            {
                if let Some(ref mut sc) = state.captured {
                    sc.super_key = state.super_key;
                }
            }

            if let Some(ref sc) = state.captured {
                if is_unmodified_typing_key(sc) {
                    ui.add_space(SPACE_XS);
                    Frame::new()
                        .fill(t.warning_bg)
                        .stroke(Stroke::new(1.0_f32, t.warning))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                draw_icon(ui, 14.0, IconKind::Alert, t.warning);
                                ui.label(
                                    RichText::new(
                                        "Tip: Adding Ctrl, Alt, or Super prevents interfering with normal typing.",
                                    )
                                    .size(TYPE_XS)
                                    .color(t.warning),
                                );
                            });
                        });
                }
            }

            ui.add_space(SPACE_MD);

            // Footer buttons
            ui.horizontal(|ui| {
                if state.captured.is_some()
                    && styled_action_button(
                        ui,
                        None,
                        "Clear",
                        t.card_alt,
                        t.muted_bg,
                        t.fg,
                        Some(t.border),
                        34.0,
                    )
                    .clicked()
                {
                    state.captured = None;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_SM, SPACE_SM);

                    let can_save = state.captured.is_some();
                    if ui
                        .add_enabled_ui(can_save, |ui| {
                            styled_action_button(
                                ui,
                                Some(IconKind::Check),
                                "Save Shortcut",
                                if can_save { t.accent } else { t.muted_bg },
                                if can_save { t.accent_hover } else { t.muted_bg },
                                if can_save { t.on_accent } else { t.muted_fg },
                                None,
                                34.0,
                            )
                        })
                        .inner
                        .clicked()
                    {
                        should_save = true;
                    }

                    if styled_action_button(
                        ui,
                        None,
                        "Cancel",
                        t.card_alt,
                        t.muted_bg,
                        t.fg,
                        Some(t.border),
                        34.0,
                    )
                    .clicked()
                    {
                        should_cancel = true;
                    }
                });
            });
        });

    if modal_resp.should_close() {
        should_cancel = true;
    }

    if should_save {
        if let Some(sc) = state.captured {
            app.apply_captured_shortcut(sc);
            return;
        }
    }

    if should_cancel {
        app.close_shortcut_capture();
    } else {
        app.shortcut_capture = Some(state);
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

        ui.add_space(SPACE_XS);

        let live_typing_blocked_by_ptt = app.config.hotkey_mode == HotkeyMode::PushToTalk
            && (app.config.shortcut.ctrl
                || app.config.shortcut.alt
                || app.config.shortcut.super_key);
        let live_typing_batch_model = app
            .active_model_info()
            .is_some_and(|m| m.engine != crate::types::ModelEngine::TinyAsr);

        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(
                    &mut app.config.live_typing,
                    "Live Typing — stream words left-to-right at the focused cursor as you speak",
                )
                .changed()
            {
                changed = true;
            }
            if app.config.live_typing && live_typing_batch_model {
                pill_badge(
                    ui,
                    "Batch model (commits on stop)",
                    t.warning_bg,
                    t.warning,
                    Some(t.warning),
                );
            } else if app.config.live_typing && live_typing_blocked_by_ptt {
                pill_badge(
                    ui,
                    "Inactive in Push-to-Talk with Ctrl/Alt/Super",
                    t.warning_bg,
                    t.warning,
                    Some(t.warning),
                );
            }
        });
        if app.config.live_typing && live_typing_batch_model {
            ui.add_space(SPACE_XS);
            Frame::new()
                .fill(t.warning_bg)
                .stroke(Stroke::new(1.0_f32, t.warning))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        draw_icon(ui, 14.0, IconKind::Alert, t.warning);
                        ui.label(
                            RichText::new(
                                "ONNX models (Parakeet, Moonshine, SenseVoice) transcribe on stop, so the pill HUD stays active and text is inserted when you stop speaking. Switch to a TinyASR pack for live streaming.",
                            )
                            .size(TYPE_XS)
                            .color(t.warning),
                        );
                    });
                });
        } else if app.config.live_typing && live_typing_blocked_by_ptt {
            ui.add_space(SPACE_XS);
            Frame::new()
                .fill(t.warning_bg)
                .stroke(Stroke::new(1.0_f32, t.warning))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        draw_icon(ui, 14.0, IconKind::Alert, t.warning);
                        ui.label(
                            RichText::new(
                                "Live Typing cannot stream while Ctrl, Alt, or Super is held in Push-to-Talk mode (text will inject on release). Switch to Toggle mode or use a modifier-free key like Pause or F9 to enable live cursor streaming.",
                            )
                            .size(TYPE_XS)
                            .color(t.warning),
                        );
                    });
                });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_key_to_name_maps_common_and_special_keys() {
        assert_eq!(egui_key_to_name(Key::Space), Some("Space"));
        assert_eq!(egui_key_to_name(Key::V), Some("V"));
        assert_eq!(egui_key_to_name(Key::Num9), Some("9"));
        assert_eq!(egui_key_to_name(Key::F12), Some("F12"));
        assert_eq!(egui_key_to_name(Key::ArrowUp), Some("ArrowUp"));
        assert_eq!(egui_key_to_name(Key::Backtick), Some("Grave"));
        assert_eq!(egui_key_to_name(Key::OpenBracket), Some("LeftBrace"));
        assert_eq!(egui_key_to_name(Key::CloseBracket), Some("RightBrace"));

        #[cfg(target_os = "linux")]
        for key in [
            Key::Space,
            Key::A,
            Key::Z,
            Key::Num0,
            Key::F1,
            Key::F12,
            Key::Tab,
            Key::Enter,
            Key::Backspace,
            Key::Insert,
            Key::Delete,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Backtick,
            Key::Minus,
            Key::Equals,
            Key::OpenBracket,
            Key::CloseBracket,
            Key::Backslash,
            Key::Semicolon,
            Key::Quote,
            Key::Comma,
            Key::Period,
            Key::Slash,
        ] {
            let name = egui_key_to_name(key).expect("key should map to name");
            assert!(
                hotkey::parse_key_name(name).is_some(),
                "mapped key name '{}' failed to parse in evdev hotkey parser",
                name
            );
        }
    }

    #[test]
    fn unmodified_typing_key_detection() {
        let bare_a = ShortcutConfig {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: false,
            key: "A".to_string(),
        };
        assert!(is_unmodified_typing_key(&bare_a));

        let bare_f9 = ShortcutConfig {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: false,
            key: "F9".to_string(),
        };
        assert!(!is_unmodified_typing_key(&bare_f9));

        let ctrl_a = ShortcutConfig {
            ctrl: true,
            ..bare_a
        };
        assert!(!is_unmodified_typing_key(&ctrl_a));
    }
}
