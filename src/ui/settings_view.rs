use super::kit::{self, Palette, Tone};
use super::{IconKind, VocalizeApp, draw_icon};
use crate::hotkey;
use crate::models::ModelManager;
use crate::types::{HotkeyMode, InjectionMode, ModelEngine, ShortcutConfig, ThemePreference};
use egui::{
    Align, ComboBox, CornerRadius, Event, Frame, Id, Key, Layout, Margin, Modal, RichText,
    ScrollArea, Slider, Stroke, Ui, Vec2, ViewportCommand,
};

pub(crate) fn show(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    ScrollArea::vertical()
        .id_salt("settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width((ui.available_width() - 14.0).min(900.0));
            show_shortcut(app, ui, p);
            show_typing(app, ui, p);
            show_recognition(app, ui, p);
            show_app(app, ui, p);
            show_system_check(app, ui, p);
        });
}

fn section(ui: &mut Ui, p: &Palette, title: &str, rows: impl FnOnce(&mut Ui)) {
    kit::heading(ui, p, title);
    ui.add_space(4.0);
    rows(ui);
    ui.add_space(30.0);
}

/// One setting: what it does on the left, its control on the right.
fn row(ui: &mut Ui, p: &Palette, title: &str, detail: &str, control: impl FnOnce(&mut Ui)) {
    kit::rule(ui, p);
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        let text_width = (ui.available_width() * 0.42).min(340.0);
        ui.allocate_ui_with_layout(
            Vec2::new(text_width, 34.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(5.0);
                ui.label(RichText::new(title).font(kit::bold(kit::BODY)).color(p.ink));
                if !detail.is_empty() {
                    ui.label(kit::soft(detail, p));
                }
            },
        );
        ui.add_space(20.0);
        ui.vertical(control);
    });
    ui.add_space(8.0);
}

fn warning(ui: &mut Ui, p: &Palette, text: &str) {
    ui.horizontal_top(|ui| {
        draw_icon(ui, 18.0, IconKind::Alert, p.warn);
        ui.add(egui::Label::new(RichText::new(text).size(kit::SMALL).color(p.warn)).wrap());
    });
}

fn show_shortcut(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let mut changed = false;
    let mut open_capture = false;

    section(ui, p, "Shortcut", |ui| {
        row(ui, p, "Dictate in any app", "Works while Vocalize is in the background.", |ui| {
            changed |= kit::switch(
                ui,
                p,
                &mut app.config.global_shortcut_enabled,
                "Dictate in any app",
            );
            if let Some(warn) = &app.hotkey_warning {
                warning(ui, p, warn);
            }
        });
        row(ui, p, "Keys", "", |ui| {
            ui.horizontal(|ui| {
                kit::keycaps(ui, p, &app.config.shortcut.display_label(), kit::BODY);
                ui.add_space(6.0);
                open_capture = kit::button(ui, p, Tone::Plain, None, "Change").clicked();
            });
        });
        row(
            ui,
            p,
            "Set keys by hand",
            "For keys the recorder cannot catch, such as Pause.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let sc = &mut app.config.shortcut;
                    changed |= ui.checkbox(&mut sc.ctrl, "Ctrl").changed();
                    changed |= ui.checkbox(&mut sc.alt, "Alt").changed();
                    changed |= ui.checkbox(&mut sc.shift, "Shift").changed();
                    changed |= ui.checkbox(&mut sc.super_key, "Super").changed();
                    ComboBox::from_id_salt("settings_trigger_key")
                        .width(120.0)
                        .selected_text(&app.config.shortcut.key)
                        .show_ui(ui, |ui| {
                            for &key in hotkey::supported_key_names() {
                                changed |= ui
                                    .selectable_value(
                                        &mut app.config.shortcut.key,
                                        key.to_string(),
                                        key,
                                    )
                                    .changed();
                            }
                        });
                });
            },
        );
        let detail = match app.config.hotkey_mode {
            HotkeyMode::Toggle => "Press once to start and again to stop.",
            HotkeyMode::PushToTalk => "Vocalize listens only while you hold the keys.",
        };
        row(ui, p, "When pressed", detail, |ui| {
            changed |= kit::choice(
                ui,
                p,
                &mut app.config.hotkey_mode,
                &[
                    (HotkeyMode::Toggle, "Start and stop"),
                    (HotkeyMode::PushToTalk, "Hold to talk"),
                ],
            );
        });
    });

    if open_capture {
        app.open_shortcut_capture();
    }
    if changed {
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

/// Dialog that records the next key combination as the global shortcut.
pub(crate) fn show_shortcut_capture_modal(
    app: &mut VocalizeApp,
    ctx: &egui::Context,
    p: &Palette,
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
                .fill(p.sheet)
                .stroke(Stroke::new(1.0_f32, p.ink_soft))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(26)),
        )
        .show(ctx, |ui| {
            ui.set_width(430.0);
            kit::heading(ui, p, "Press the new shortcut");
            ui.label(kit::soft(
                format!(
                    "It replaces {}. Esc cancels.",
                    app.config.shortcut.display_label()
                ),
                p,
            ));
            ui.add_space(22.0);

            let held = [
                (live_modifiers.ctrl, "Ctrl"),
                (live_modifiers.alt, "Alt"),
                (live_modifiers.shift, "Shift"),
                (state.super_key, "Super"),
            ]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect::<Vec<_>>()
            .join(" + ");
            let shown = state.captured.as_ref().map_or(held, ShortcutConfig::display_label);
            ui.horizontal(|ui| {
                ui.set_min_height(44.0);
                if shown.is_empty() {
                    ui.label(
                        RichText::new("Waiting for your keys")
                            .font(kit::serif(kit::TRANSCRIPT))
                            .color(p.pen),
                    );
                } else {
                    kit::keycaps(ui, p, &shown, 24.0);
                }
            });
            ui.add_space(18.0);

            ui.horizontal(|ui| {
                if kit::switch(ui, p, &mut state.super_key, "Include the Super key")
                    && let Some(sc) = &mut state.captured
                {
                    sc.super_key = state.super_key;
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new("Include the Super key").color(p.ink));
                    ui.label(kit::soft("Many desktops keep Super for themselves.", p));
                });
            });

            if state.captured.as_ref().is_some_and(is_unmodified_typing_key) {
                ui.add_space(8.0);
                warning(
                    ui,
                    p,
                    "This key alone would start dictation while you type. Add Ctrl, Alt or Super.",
                );
            }
            ui.add_space(22.0);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(state.captured.is_some(), |ui| {
                    should_save = kit::button(ui, p, Tone::Ink, None, "Save shortcut").clicked();
                });
                if kit::button(ui, p, Tone::Plain, None, "Cancel").clicked() {
                    should_cancel = true;
                }
                if state.captured.is_some()
                    && kit::button(ui, p, Tone::Plain, None, "Try again").clicked()
                {
                    state.captured = None;
                }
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

fn show_typing(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let mut changed = false;
    let sc = &app.config.shortcut;
    let held_keys_block_live = app.config.hotkey_mode == HotkeyMode::PushToTalk
        && (sc.ctrl || sc.alt || sc.super_key);
    let writes_in_phrases = app
        .active_model_info()
        .is_some_and(|m| m.engine != ModelEngine::TinyAsr);

    section(ui, p, "Typing into other apps", |ui| {
        row(
            ui,
            p,
            "Live typing",
            "Words appear at the cursor while you speak, not only after each phrase.",
            |ui| {
                changed |= kit::switch(ui, p, &mut app.config.live_typing, "Live typing");
                if app.config.live_typing && held_keys_block_live {
                    warning(
                        ui,
                        p,
                        "Paused for this shortcut: held Ctrl, Alt or Super would mix with the text, so it is typed when you let go. Use \"Start and stop\", or a single key such as Pause or F9.",
                    );
                } else if app.config.live_typing && writes_in_phrases {
                    ui.label(kit::soft("This model updates in phrases, at short pauses.", p));
                }
            },
        );
        let detail = match app.config.injection_mode {
            InjectionMode::SmartAuto => {
                "Types plain letters as keystrokes and pastes everything else."
            }
            InjectionMode::ClipboardPaste => {
                "Copies the text and pastes it with Ctrl+V. This replaces your clipboard."
            }
            InjectionMode::DirectUinput => {
                "Types every character as a keystroke. Only plain English letters and signs."
            }
        };
        row(ui, p, "Method", detail, |ui| {
            changed |= kit::choice(
                ui,
                p,
                &mut app.config.injection_mode,
                &[
                    (InjectionMode::SmartAuto, "Automatic"),
                    (InjectionMode::ClipboardPaste, "Paste"),
                    (InjectionMode::DirectUinput, "Keystrokes"),
                ],
            );
        });
        row(ui, p, "Space after each phrase", "", |ui| {
            changed |= kit::switch(
                ui,
                p,
                &mut app.config.trailing_space,
                "Space after each phrase",
            );
        });
    });

    if changed {
        app.save_config();
    }
}

fn show_recognition(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let mut changed = false;
    let mut download_lid = false;
    let mut refresh_mics = false;

    section(ui, p, "Microphone and recognition", |ui| {
        row(ui, p, "Microphone", "", |ui| {
            const DEFAULT: &str = "System default";
            let current = app.config.input_device.as_deref().map_or(DEFAULT, |name| {
                app.input_devices
                    .iter()
                    .find(|d| d.name == name)
                    .map_or(name, |d| d.description.as_str())
            });
            let mut picked = None;
            ComboBox::from_id_salt("settings_mic_select")
                .width(ui.available_width().min(380.0))
                .selected_text(current)
                .truncate()
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(app.config.input_device.is_none(), DEFAULT)
                        .clicked()
                    {
                        picked = Some(None);
                    }
                    for dev in &app.input_devices {
                        let selected = app.config.input_device.as_ref() == Some(&dev.name);
                        if ui.selectable_label(selected, &dev.description).clicked() {
                            picked = Some(Some(dev.name.clone()));
                        }
                    }
                });
            refresh_mics = kit::button(ui, p, Tone::Plain, None, "Look for microphones").clicked();
            if let Some(device) = picked {
                app.config.input_device = device;
                changed = true;
            }
        });
        row(
            ui,
            p,
            "Detect the language",
            "Needs the TinyLID helper, a 4 MB download.",
            |ui| {
                changed |= kit::switch(
                    ui,
                    p,
                    &mut app.config.auto_detect_language,
                    "Detect the language",
                );
                if let Some(progress) = app.active_downloads.get("tinylid") {
                    ui.horizontal(|ui| {
                        kit::progress(ui, p, progress.fraction(), progress.decompressing, 160.0);
                    });
                } else if !app.is_tinylid_installed() {
                    download_lid = kit::button(
                        ui,
                        p,
                        Tone::Plain,
                        Some(IconKind::Download),
                        "Download TinyLID",
                    )
                    .clicked();
                }
            },
        );
        row(
            ui,
            p,
            "Priority",
            "Speed uses less processor time and battery (beam width 1 instead of 4).",
            |ui| {
                changed |= kit::choice(
                    ui,
                    p,
                    &mut app.config.beam_width,
                    &[(4, "Accuracy"), (1, "Speed")],
                );
            },
        );
        row(ui, p, "Processor threads", "Automatic suits most computers.", |ui| {
            let slider = Slider::new(&mut app.config.threads, 0..=16).custom_formatter(|v, _| {
                if v == 0.0 {
                    "Automatic".to_owned()
                } else {
                    format!("{v:.0}")
                }
            });
            changed |= ui.add(slider).changed();
        });
    });

    if refresh_mics {
        app.refresh_devices();
        let found = match app.input_devices.len() {
            1 => "Found 1 microphone".to_owned(),
            n => format!("Found {n} microphones"),
        };
        app.set_banner(found, false);
    }
    if download_lid && let Some(lid) = ModelManager::find_by_id("tinylid") {
        app.start_download(lid);
    }
    if changed {
        app.save_config();
    }
}

fn show_app(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    let mut changed = false;
    section(ui, p, "App", |ui| {
        row(ui, p, "Theme", "", |ui| {
            let mut theme = app.config.theme;
            if kit::choice(
                ui,
                p,
                &mut theme,
                &[
                    (ThemePreference::Auto, "Same as system"),
                    (ThemePreference::Light, "Light"),
                    (ThemePreference::Dark, "Dark"),
                ],
            ) {
                app.set_theme_preference(ui.ctx(), theme);
            }
        });
        row(
            ui,
            p,
            "Stay ready after closing",
            "Closing the window minimizes it, so the shortcut keeps working. Start with --background for no window at all.",
            |ui| {
                changed = kit::switch(
                    ui,
                    p,
                    &mut app.config.run_in_background,
                    "Stay ready after closing",
                );
            },
        );
        row(ui, p, "Quit Vocalize", "The shortcut stops working until you open it again.", |ui| {
            if kit::button(ui, p, Tone::Plain, None, "Quit").clicked() {
                app.force_quit = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        });
    });
    if changed {
        app.save_config();
    }
}

fn show_system_check(app: &mut VocalizeApp, ui: &mut Ui, p: &Palette) {
    section(ui, p, "System check", |ui| {
        let d = &app.diagnostics;
        let found = |tool: &str| !tool.to_ascii_lowercase().starts_with("none");
        for (title, detail, ok) in [
            ("Shortcut keys", &d.evdev_detail, d.evdev_accessible),
            ("Typing", &d.uinput_detail, d.uinput_accessible),
            ("Sound recording", &d.audio_backend, found(&d.audio_backend)),
            ("Clipboard", &d.clipboard_tool, found(&d.clipboard_tool)),
        ] {
            row(ui, p, title, "", |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(2.0);
                    let (icon, color, state) = if ok {
                        (IconKind::Check, p.ink, "Works")
                    } else {
                        (IconKind::Alert, p.red, "Needs attention")
                    };
                    draw_icon(ui, 18.0, icon, color);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(state).font(kit::bold(kit::BODY)).color(color));
                        ui.label(kit::soft(detail, p));
                    });
                });
            });
        }
        if kit::button(ui, p, Tone::Plain, None, "Check again").clicked() {
            app.refresh_diagnostics();
            app.set_banner("Checked the system again", false);
        }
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
