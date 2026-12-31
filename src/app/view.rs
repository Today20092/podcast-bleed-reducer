//! What the window shows: every `view` method of the app.
use super::*;
// Named so it wins over the standard `column!` macro, which a glob import does not.
use iced::widget::column;

impl CleanSlateApp {
    pub(super) fn shortcut_reference(&self) -> Element<'_, Message> {
        let mut content = column![
            row![
                text("Keyboard shortcuts").size(24),
                Space::new().width(Fill),
                button("Close    Esc")
                    .style(quiet_button)
                    .on_press(LegacyButton::CloseHelp)
            ]
            .spacing(16),
            text_input("Find a command, key or gesture", &self.shortcut_filter)
                .on_input(Message::FilterShortcuts)
                .padding(10),
        ]
        .spacing(12)
        .width(Fill)
        .padding([0, 12]);
        let mut groups: Vec<(&str, Vec<_>)> = Vec::new();
        for definition in DEFINITIONS {
            let heading = definition.context.name();
            let index = groups
                .iter()
                .position(|(name, _)| *name == heading)
                .unwrap_or_else(|| {
                    groups.push((heading, Vec::new()));
                    groups.len() - 1
                });
            groups[index].1.push((
                self.command_name(definition.command).to_owned(),
                self.shortcuts.hint(definition.command),
                if definition.command == Command::SaveExample {
                    "Enter also confirms.".to_owned()
                } else {
                    String::new()
                },
            ));
        }
        let fixed = [
            (
                "Cancel interaction or clear selection",
                "Escape",
                "Cancel the active edit first; otherwise clear selection.",
            ),
            ("Seek", "Click waveform", ""),
            ("Select range and label speakers", "Drag waveform", ""),
            (
                "Fit temporary range",
                "Alt+drag",
                "Keeps selection, labels and gain. Zoom lock preference applies.",
            ),
            (
                "Zoom around pointer",
                "Wheel | Ctrl+wheel",
                "Preserves lock unless Unlock playhead when zooming is enabled.",
            ),
            (
                "Pan",
                "Middle-button drag",
                "Repositions an existing playhead lock on release.",
            ),
            (
                "Adjust sound parameter",
                "Drag dial | Wheel",
                "Hold Shift for fine adjustment.",
            ),
            (
                "Type exact value",
                "Double-click dial | Click value",
                "Enter saves; Escape cancels.",
            ),
            (
                "Select or resize example",
                "Click label strip | Drag selected handles",
                "Escape cancels resizing.",
            ),
            (
                "Open actions",
                "Right-click waveform | Right-click label",
                "",
            ),
            (
                "Commit value / track name",
                "Enter",
                "Text entry owns its keys.",
            ),
            (
                "Cancel value / track name",
                "Escape",
                "Keeps the last valid value.",
            ),
            (
                "Focus next / previous",
                "Tab | Shift+Tab",
                "Standard widget focus navigation is reserved.",
            ),
            (
                "Reset sound parameter",
                if cfg!(target_os = "macos") {
                    "Command+click | Right-click value"
                } else {
                    "Ctrl+click | Right-click value"
                },
                "",
            ),
            (
                "Confirm / close dialog",
                "Enter | Escape",
                "Dialogs own confirmation and cancellation.",
            ),
            (
                "Scroll reference / credits",
                "PageUp | PageDown | Home | End",
                "",
            ),
        ]
        .into_iter()
        .map(|(action, binding, condition)| {
            (action.to_owned(), binding.to_owned(), condition.to_owned())
        })
        .collect::<Vec<_>>();
        let query = self.shortcut_filter.trim().to_lowercase();
        let mut found = false;
        groups.push(("Mouse, text & dialogs", fixed));
        for (heading, entries) in groups {
            let mut entries = entries
                .into_iter()
                .filter(|(name, binding, note)| {
                    shortcut_matches(&query, name, binding, &format!("{heading} {note}"))
                })
                .peekable();
            if entries.peek().is_none() {
                continue;
            }
            found = true;
            content = content.push(text(heading).size(15).color(self.appearance.colors().muted));
            for (action, binding, condition) in entries {
                content = content.push(
                    responsive(move |size| {
                        let mut description = column![text(action.clone()).size(14)]
                            .spacing(4)
                            .width(Fill);
                        if !condition.is_empty() {
                            description = description.push(text(condition.clone()).size(13).style(
                                |theme: &Theme| text::Style {
                                    color: Some(colors(theme).muted),
                                },
                            ));
                        }
                        let mut bindings = column![].spacing(5);
                        for (alternative_index, alternative) in binding.split(" | ").enumerate() {
                            if alternative_index > 0 {
                                bindings =
                                    bindings.push(text("or").size(12).style(|theme: &Theme| {
                                        text::Style {
                                            color: Some(colors(theme).muted),
                                        }
                                    }));
                            }
                            let visual: Element<'_, Message> =
                                if alternative.to_lowercase().contains("click")
                                    || alternative.to_lowercase().contains("drag")
                                    || alternative.to_lowercase().contains("wheel")
                                    || alternative == "Typing"
                                {
                                    text(alternative.to_owned()).size(13).into()
                                } else {
                                    let mut chord = row![].spacing(4).align_y(iced::Center);
                                    for (index, key) in alternative.split('+').enumerate() {
                                        if index > 0 {
                                            chord = chord.push(text("+").size(12));
                                        }
                                        chord = chord.push(
                                            container(text(key.to_owned()).size(13))
                                                .padding([3, 6])
                                                .style(|theme: &Theme| {
                                                    let c = colors(theme);
                                                    container::Style {
                                                        text_color: Some(c.text),
                                                        background: Some(c.control.into()),
                                                        border: iced::Border {
                                                            color: c.border,
                                                            width: 1.0,
                                                            radius: 3.0.into(),
                                                        },
                                                        ..Default::default()
                                                    }
                                                }),
                                        );
                                    }
                                    chord.wrap().into()
                                };
                            bindings = bindings.push(visual);
                        }
                        let body: Element<'_, Message> = if size.width < 560.0 {
                            column![description, bindings].spacing(8).into()
                        } else {
                            row![description, bindings.width(220)].spacing(20).into()
                        };
                        column![
                            container(body).padding([6, 0]).width(Fill),
                            container(Space::new().height(1))
                                .width(Fill)
                                .style(|theme: &Theme| container::Style {
                                    background: Some(colors(theme).panel_border.into()),
                                    ..Default::default()
                                }),
                        ]
                        .width(Fill)
                        .into()
                    })
                    .height(Length::Shrink),
                );
            }
        }
        if !found {
            content = content.push(text("No matching shortcuts").size(15));
        }
        content.into()
    }

    pub(super) fn view(&self) -> Element<'_, Message> {
        if self.preset_dialog.is_some() {
            return responsive(move |size| {
                stack![
                    self.workspace(compact_workspace(size.width), size.height, size.width),
                    opaque(
                        container(self.preset_view())
                            .center_x(Fill)
                            .center_y(Fill)
                            .style(|theme| container::Style {
                                background: Some(colors(theme).scrim.into()),
                                ..Default::default()
                            })
                    )
                ]
                .into()
            })
            .into();
        }
        if let Some(dialog) = &self.update_dialog {
            let status = status_line(&dialog.status).clone();
            let mut body = column![
                text("CleanSlate updates").size(24),
                text(format!("Installed: {}", env!("CARGO_PKG_VERSION"))),
                text(status),
                iced::widget::checkbox(dialog.prereleases)
                    .label("Include prereleases for this check")
                    .on_toggle(Message::UpdatePrereleases)
            ]
            .spacing(14);
            if let Some(offer) = &dialog.offer {
                body = body
                    .push(text(format!("Available: {}", offer.version)))
                    .push(text(offer.page()))
                    .push(text(
                        crate::updater::manual_asset(&offer.version).map_or_else(
                            || "No native package is advertised for this architecture.".into(),
                            |name| format!("Manual package: {name}"),
                        ),
                    ))
                    .push(scrollable(text(&offer.notes)).height(180));
            }
            if let Some(prepared) = &dialog.prepared {
                body = body.push(text(format!(
                    "Recovery instructions: {}",
                    prepared.transaction.join("RECOVERY.txt").display()
                )));
            }
            let installable = &dialog.eligibility;
            if let Err(reason) = &installable {
                body = body.push(text(format!("Manual update: {reason}")));
            }
            for (label, command) in [
                ("Check now", Command::CheckUpdates),
                ("Download and verify", Command::DownloadUpdate),
                ("Restart and install", Command::RestartUpdate),
                (
                    "Resume recovery / keep previous version",
                    Command::ResumeUpdateRecovery,
                ),
                ("Cancel download/check", Command::CancelUpdate),
                ("Remove retained previous version", Command::CleanupUpdate),
                ("Manual download", Command::ManualUpdate),
                ("Close", Command::CloseUpdate),
            ] {
                body = body.push(self.action_control(
                    command,
                    button(text(label)).width(Fill).style(secondary_button),
                ));
            }
            return container(scrollable(container(body).padding(24).max_width(680)))
                .center_x(Fill)
                .center_y(Fill)
                .into();
        }
        if self.menu_open || self.app_dialog.is_some() {
            return responsive(|size| {
                let content: Element<'_, Message> = if self.menu_open {
                    let mut items = column![].spacing(4).width(Fill);
                    for (index, label) in ["Settings", "Keyboard shortcuts", "Help", "GitHub", "Report a bug", "About", "Purchase CleanSlate", "Check for updates", "Close"].into_iter().enumerate() {
                        if matches!(index, 2 | 5 | 6) {
                            items = items.push(container(iced::widget::rule::horizontal(1)).padding([6, 12]));
                        }
                        let hint = match index {
                            2..=4 => "↗".into(),
                            1 => self.shortcuts.hint(Command::Reference),
                            6 => self.shortcuts.hint(Command::Support),
                            7 => self.shortcuts.hint(Command::CheckUpdates),
                            8 => "Esc".into(),
                            _ => String::new(),
                        };
                        let selected = index == self.menu_selected;
                        let item = button(row![text(label).width(Fill), text(hint).size(14)].spacing(16).align_y(iced::Center))
                            .width(Fill).padding([10, 12]).keyboard_enabled(false).selected(selected)
                            .style(move |theme, status| flat_button(theme, status, selected));
                        items = items.push(if index == 6 { item.on_press(RegisteredButton(Command::Support)) } else if index==7 {item.on_press(RegisteredButton(Command::CheckUpdates))} else { item.on_press(legacy_menu_action(index)) });
                    }
                    if let Some(feedback) = &self.app_feedback { items = items.push(container(text(feedback).size(14)).padding([6, 12])); }
                    container(scrollable(items).id("app-dialog")).max_height((size.height - 80.0).max(120.0)).into()
                } else if self.app_dialog == Some(AppDialog::Support) {
                    let selected = self.support_selected;
                    let mut body = column![
                        text("Purchase CleanSlate").size(24),
                        text("Free and open source").size(18),
                        text("Every feature is free. An optional purchase supports development, testing and maintenance."),
                        text("Purchases cover today’s version. Roadmap plans can change.").size(14),
                    ].spacing(14);
                    for (index, label, command) in [(1, "Purchase on Ko-fi · choose an amount", Command::Purchase), (2, "Support on GitHub Sponsors · one-time or monthly", Command::Sponsor), (3, "View roadmap", Command::Roadmap)] {
                        body = body.push(button(text(format!("{}{}", if selected == index { "› " } else { "" }, label))).width(Fill).keyboard_enabled(false).selected(selected == index).style(secondary_button).on_press(RegisteredButton(command)));
                    }
                    body = body.push(text("Your browser handles payment. CleanSlate never sees payment details.").size(14))
                        .push(iced::widget::checkbox(self.hide_support_intro).label(if selected == 4 { "› Don't show again" } else { "Don't show again" }).on_toggle(Message::HideSupportIntro));
                    if let Some(feedback) = &self.app_feedback { body = body.push(text(feedback).size(14)); }
                    column![scrollable(body).id("app-dialog").height((size.height - 220.0).clamp(140.0, 560.0)), button(if selected == 0 { "› Continue    Esc" } else { "Continue    Esc" }).keyboard_enabled(false).selected(selected == 0).style(primary_button).on_press(LegacyButton::CloseHelp)].spacing(16).into()
                } else {
                    let about = self.app_dialog == Some(AppDialog::About);
                    let mut body = column![text(if about { "About CleanSlate" } else { "Settings" }).size(24)].spacing(14).width(Fill).padding([0, 12]);
                    if about {
                        body = body.push(text(self.version_details.clone().unwrap_or_else(|| version_info(env!("CARGO_PKG_VERSION"), None, std::env::consts::OS, std::env::consts::ARCH))))
                            .push(text("License: MIT · Copyright © 2026 CleanSlate contributors"))
                            .push(text("CleanSlate is a local, non-destructive podcast automixer."))
                            .push(button(if self.about_selected == 2 { "› Purchase CleanSlate · optional one-time payment" } else { "Purchase CleanSlate · optional one-time payment" }).keyboard_enabled(false).on_press(RegisteredButton(Command::Support)))
                            .push(text("Credits & references").size(18))
                            .push(text("Interface: Iced. Audio playback: Rodio. Decoding: Symphonia and bwavfile. Resampling: Rubato. Ownership models: Linfa, nalgebra and ndarray. Serialization: Serde. Integrity: SHA-2."))
                            .push(text("Speech detection: embedded Silero VAD, used through ONNX Runtime (ort). Silero VAD and ONNX Runtime carry MIT licenses. Bundled runtime notices and each component's licenses remain authoritative; CleanSlate's MIT license does not relicense dependencies."))
                            .push(text("See the distribution's THIRD-PARTY-NOTICES.txt and licenses directory. Model references and runtime notices are recorded in docs/licenses/embedded-model-runtime.txt in the repository."))
                            .push(text("Outline icons: Lucide Icons and Contributors; ISC, with MIT notices for Feather-derived icons."))
                            .push(text(include_str!("../../assets/lucide/LICENSE")).size(12))
                            .push(text(include_str!("../../LICENSE")).size(12));
                    } else {
                        let mut themes = row![].spacing(4);
                        for (index, appearance, label) in [(0, Appearance::Dark, "Dark"), (1, Appearance::Light, "Light")] {
                            let label = match (self.settings_selected == index, appearance) {
                                (true, Appearance::Dark) => "› Dark",
                                (true, Appearance::Light) => "› Light",
                                _ => label,
                            };
                            themes = themes.push(segment(label, self.appearance == appearance).keyboard_enabled(false).on_press(LegacyButton::Appearance(appearance)));
                        }
                        body = body.push(text("Appearance").size(18)).push(themes);
                        if let Some(error) = &self.appearance_error { body = body.push(text(error).color(self.appearance.colors().error)); }
                        body = body.push(text("Timeline").size(18))
                            .push(iced::widget::checkbox(self.unlock_playhead_when_zooming)
                                .label(if self.settings_selected == 2 { "› Unlock playhead when zooming" } else { "Unlock playhead when zooming" })
                                .on_toggle(Message::UnlockOnZoom));
                        body = body.push(text("Keyboard shortcuts").size(18))
                            .push(text("Change a shortcut, then press Enter to apply or Esc to cancel.").size(14))
                            .push(button(if self.settings_selected == 3 { "› Restore all defaults" } else { "Restore all defaults" }).style(secondary_button).on_press(LegacyButton::RestoreAllShortcuts));
                        if let Some((command, proposed)) = &self.shortcut_capture {
                            body = body.push(text(format!("Changing {} · {}", self.command_name(*command), proposed.as_ref().map_or_else(|| "Press a key…".into(), Binding::label))))
                                .push(button("Apply").on_press_maybe(proposed.as_ref().filter(|binding| self.shortcuts.validate(*command, Some(binding)).is_ok()).map(|_| LegacyButton::ApplyShortcut)));
                        }
                        for (index, definition) in DEFINITIONS.iter().enumerate() {
                            let command = definition.command;
                            let selected = self.settings_selected;
                            let item = row![
                                column![text(self.command_name(command)).size(15),
                                    text(definition.context.name()).size(13).color(self.appearance.colors().muted)].spacing(3).width(Fill),
                                container(text(self.shortcuts.hint(command)).size(14)).padding([4,8]).style(editor_panel),
                                button(if selected == 4 + index * 3 { "› Change" } else { "Change" }).style(secondary_button).on_press(LegacyButton::CaptureShortcut(command)),
                                button(if selected == 5 + index * 3 { "› Restore" } else { "Restore" }).style(quiet_button).on_press(LegacyButton::RestoreShortcut(command)),
                                button(text(format!("{}{}", if selected == 6 + index * 3 { "› " } else { "" }, if command == Command::SaveProject { "Remove extra" } else { "Unbind" }))).style(quiet_button).on_press(LegacyButton::UnbindShortcut(command)),
                            ].spacing(8).align_y(iced::Center);
                            body = body.push(item);
                        }
                    }
                    let mut actions = row![].spacing(12);
                    if about { actions = actions.push(button(if self.about_selected == 0 { "› Copy version info" } else { "Copy version info" }).on_press_maybe(self.copy_request.is_none().then_some(LegacyButton::CopyVersion))); }
                    actions = actions.push(button(if (about && self.about_selected == 1) || (!about && self.settings_selected == 4 + DEFINITIONS.len() * 3) { "› Close    Esc" } else { "Close    Esc" }).on_press(LegacyButton::CloseHelp));
                    let mut panel = column![scrollable(body).id("app-dialog").width(Fill).height((size.height - 220.0).clamp(140.0, 560.0)), actions].spacing(16).width(Fill);
                    if let Some(feedback) = &self.app_feedback { panel = panel.push(text(feedback).size(14)); }
                    panel.into()
                };
                let panel = container(crate::gui_controls::focus_scope(content, false)).padding(if self.menu_open { 12 } else { 24 }).width(Fill).max_width(if self.menu_open { 420 } else { 720 }).style(container::rounded_box);
                if self.menu_open {
                    stack![
                        self.workspace(compact_workspace(size.width), size.height, size.width),
                        opaque(mouse_area(container(Space::new()).width(Fill).height(Fill).style(|theme| container::Style { background: Some(colors(theme).scrim.into()), ..Default::default() })).on_press(Message::CloseHelp)),
                        container(opaque(panel)).padding([62,16]).align_right(Fill).align_top(Fill),
                    ].into()
                } else {
                    stack![self.workspace(compact_workspace(size.width), size.height, size.width), opaque(container(panel).center_x(Fill).center_y(Fill).style(|theme| container::Style { background: Some(colors(theme).scrim.into()), ..Default::default() }))].into()
                }
            }).into();
        }
        if self.help_open || self.shortcuts_open {
            return responsive(|size| {
                let content = if self.shortcuts_open {
                    self.shortcut_reference()
                } else {
                    column![
                        text("Help").size(24),
                        text("↑ ↓  Navigate     Enter  Open     Esc  Close").size(14),
                        self.shortcut_control(
                            Command::Reference,
                            button(text(format!(
                                "{}Keyboard shortcuts    {}",
                                if self.help_close_selected { "" } else { "› " },
                                self.shortcuts.hint(Command::Reference)
                            )))
                            .on_press(LegacyButton::KeyboardShortcuts)
                        ),
                        button(if self.help_close_selected {
                            "› Close"
                        } else {
                            "Close"
                        })
                        .on_press(LegacyButton::CloseHelp)
                    ]
                    .spacing(16)
                    .into()
                };
                stack![
                    self.workspace(compact_workspace(size.width), size.height, size.width),
                    opaque(
                        container(
                            container(
                                scrollable(crate::gui_controls::focus_scope(content, false))
                                    .id("shortcut-reference")
                                    .width(Fill)
                                    .height(
                                        (size.height - 120.0).clamp(
                                            160.0,
                                            if self.help_open { 180.0 } else { 620.0 }
                                        )
                                    )
                            )
                            .padding(24)
                            .width(Fill)
                            .max_width(if self.help_open { 460 } else { 760 })
                            .style(container::rounded_box)
                        )
                        .center_x(Fill)
                        .center_y(Fill)
                        .style(|theme| container::Style {
                            background: Some(colors(theme).scrim.into()),
                            ..Default::default()
                        })
                    )
                ]
                .into()
            })
            .into();
        }
        if let Some(dialog) = &self.export.dialog {
            return stack![
                responsive(|size| self.workspace(
                    compact_workspace(size.width),
                    size.height,
                    size.width
                )),
                opaque(
                    container(
                        container(scrollable(self.export_settings_view(dialog)))
                            .padding(24)
                            .max_width(680)
                            .style(container::rounded_box)
                    )
                    .center_x(Fill)
                    .center_y(Fill)
                    .style(|theme| container::Style {
                        background: Some(colors(theme).scrim.into()),
                        ..Default::default()
                    })
                ),
            ]
            .into();
        }
        if self.import_dialog {
            return responsive(|size| {
                stack![
                    self.workspace(compact_workspace(size.width), size.height, size.width),
                    opaque(
                        container(
                            self.import_settings_view((size.height - 48.0).clamp(160.0, 600.0))
                        )
                        .padding(24)
                        .center_x(Fill)
                        .center_y(Fill)
                        .style(|theme| container::Style {
                            background: Some(colors(theme).scrim.into()),
                            ..Default::default()
                        })
                    )
                ]
                .into()
            })
            .into();
        }
        responsive(|size| {
            let count = self
                .project
                .as_ref()
                .map_or(0, |project| project.sources.len());
            self.workspace(
                compact_workspace(size.width) && count <= 3,
                size.height,
                size.width,
            )
        })
        .into()
    }

    pub(super) fn import_settings_view(&self, height: f32) -> Element<'_, Message> {
        let selected = self
            .imports
            .selected_channels(self.project.as_ref())
            .count();
        let mut choices = column![].spacing(10).width(Fill).padding(iced::Padding {
            right: 14.0,
            ..iced::Padding::default()
        });
        if !self.imports.choices.is_empty() {
            let available = crate::import_session::MAX_TRACKS
                .saturating_sub(self.imports.reserved_track_count(self.project.as_ref()));
            if selected > available {
                choices = choices.push(
                    text(format!("Select up to {available} tracks"))
                        .size(14)
                        .color(self.appearance.colors().warning),
                );
            }
        }
        let mut previous = None;
        for (index, choice) in self.imports.choices.iter().enumerate() {
            if previous != Some(&choice.source.path) {
                choices = choices.push(hinted(
                    text(
                        choice
                            .source
                            .path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    )
                    .size(16),
                    choice.source.path.display().to_string(),
                ));
                previous = Some(&choice.source.path);
            }
            let channel = choice
                .source
                .channel
                .map_or_else(|| "Mono".into(), |ch| format!("Ch {}", ch + 1));
            choices = choices.push(
                container(
                    row![
                        iced::widget::checkbox(choice.selected)
                            .on_toggle(move |selected| Message::ImportChannel(index, selected)),
                        text("●").color(self.appearance.colors().track(index)),
                        text_input("Track name", choice.source.name.as_deref().unwrap_or(""))
                            .on_input(move |name| Message::ImportChannelName(index, name))
                            .width(Fill),
                        text(channel).size(14).width(60),
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                )
                .padding(10)
                .style(editor_panel),
            );
        }
        if self.imports.choices.is_empty() && self.imports.is_busy() {
            choices = choices.push(text(
                self.imports
                    .loading()
                    .map_or("Inspecting source tracks…", |loading| loading.stage),
            ));
            for (index, path) in self
                .imports
                .loading_paths(self.project.as_ref())
                .iter()
                .enumerate()
            {
                choices = choices.push(
                    text(format!("Track {}: {}", index + 1, path.display()))
                        .width(Fill)
                        .wrapping(text::Wrapping::WordOrGlyph),
                );
                if let Some(loading) = self.imports.loading()
                    && let Some(cache) = loading.waveforms.get(index)
                {
                    choices = choices.push(
                        canvas(
                            TimelineCanvas::waveform(
                                cache,
                                &loading.timeline,
                                Message::Timeline,
                                None,
                                false,
                            )
                            .with_display(self.waveform_display)
                            .with_revision(self.waveform_revision),
                        )
                        .width(Fill)
                        .height(56),
                    );
                }
            }
        }
        for message in &self.messages {
            choices = choices.push(
                text(message)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        let committing = self
            .imports
            .loading()
            .is_some_and(|loading| loading.committing);
        let mut actions = row![
            Space::new().width(Fill),
            button(if committing { "Finishing…" } else { "Cancel" })
                .style(quiet_button)
                .on_press_maybe((!committing).then_some(LegacyButton::CancelChannels))
        ]
        .spacing(12);
        if !self.imports.choices.is_empty() {
            actions = actions.push(
                button("Import")
                    .style(primary_button)
                    .on_press_maybe((selected > 0).then_some(LegacyButton::ConfirmChannels)),
            );
        }
        container(
            column![
                text(if self.imports.choices.is_empty() {
                    "Preparing tracks".into()
                } else if selected == 1 {
                    "Import 1 track".into()
                } else {
                    format!("Import {selected} tracks")
                })
                .size(24),
                scrollable(choices).height(Fill),
                actions
            ]
            .spacing(12),
        )
        .padding(24)
        .width(Fill)
        .max_width(680)
        .height(height)
        .style(container::rounded_box)
        .into()
    }

    pub(super) fn import_display_rows(&self) -> Vec<ImportDisplayRow> {
        let mut rows = vec![];
        if let Some(project) = &self.project {
            for (index, source) in project.sources.iter().enumerate() {
                if !self
                    .imports
                    .jobs()
                    .iter()
                    .any(|job| job.track_ids.contains(&source.track_id))
                {
                    rows.push((Some(index), None));
                }
            }
        }
        for (job_index, job) in self.imports.jobs().iter().enumerate() {
            for channel in 0..job.sources.len() {
                if job.accepted {
                    if let Some(index) = self.project.as_ref().and_then(|p| {
                        p.sources
                            .iter()
                            .position(|s| s.track_id == job.track_ids[channel])
                    }) {
                        rows.push((Some(index), None));
                    }
                } else {
                    rows.push((None, Some((job_index, channel))));
                }
            }
        }
        rows
    }

    pub(super) fn export_source_order(&self) -> Vec<usize> {
        self.import_display_rows()
            .into_iter()
            .filter_map(|(accepted, _)| accepted)
            .collect()
    }

    pub(super) fn workspace_status(&self) -> String {
        if self.imports.is_busy() {
            let queued = self
                .imports
                .jobs()
                .iter()
                .filter(|job| {
                    !job.accepted
                        && job.error.is_none()
                        && job.events.is_none()
                        && job.ready.is_none()
                })
                .count();
            let stage = self
                .imports
                .jobs()
                .iter()
                .find(|job| job.events.is_some())
                .map_or("Inspecting source metadata", |job| job.status.as_str());
            return format!(
                "{} accepted · {} pending · {queued} queued · {stage}",
                self.project.as_ref().map_or(0, |p| p.sources.len()),
                self.imports
                    .jobs()
                    .iter()
                    .filter(|j| !j.accepted)
                    .map(|j| j.sources.len())
                    .sum::<usize>()
            );
        }
        if self.project.is_none() {
            return "Import tracks to begin".into();
        }
        if self.analysis.running().is_some() {
            return "Analyzing".into();
        }
        if !self.analysis.draft_examples().is_empty() {
            return "Draft · confirm the examples to export".into();
        }
        if !self.readiness.missing_speakers.is_empty() || !self.readiness.room_tone {
            return "Add speaker and room-tone examples".into();
        }
        if self.analysis.result.is_some() {
            if !self.readiness.analysis_matches {
                return "Analysis needs updating".into();
            }
            return String::new();
        }
        "Examples ready · run Analyze".into()
    }

    pub(super) fn next_action(&self) -> String {
        let Some(project) = &self.project else {
            return "Open a project or import speaker tracks, including multichannel WAVs.".into();
        };
        if self.imports.is_busy() {
            return "Wait for tracks to finish loading before labeling or analyzing.".into();
        }
        if self.analysis.running().is_some() {
            return "Analyzing. Original playback remains available.".into();
        }
        if !project.pending_source_reviews().is_empty()
            || project.sources.iter().any(|source| !source.available)
        {
            return "Review source files below before Analyze or Export.".into();
        }
        if !self.analysis.draft_examples().is_empty() {
            return "Listen to the draft. If it sounds right, confirm its examples to export."
                .into();
        }
        if let Some(progress) = crate::example_status::progress(
            project.sources.len(),
            &self.readiness.missing_speakers,
            self.readiness.room_tone,
            self.analysis.auto_update(),
        ) {
            return progress;
        }
        if project.require_alignment().is_err() {
            return "Confirm synchronized recording starts below before Analyze.".into();
        }
        if !self.analysis.rejected_examples().is_empty()
            && (self.analysis.stale || self.analysis.result.is_none())
        {
            return "Fix the examples marked on the tracks.".into();
        }
        if self.analysis.error.is_some() {
            return "Fix the issue above, then run Analyze to retry.".into();
        }
        if self.analysis.stale || self.analysis.result.is_none() {
            return if self.analysis.auto_update() {
                "Analysis runs automatically."
            } else {
                "Run Analyze to apply your saved examples."
            }
            .into();
        }
        "Audition Processed or Removed, then export.".into()
    }

    pub(super) fn analysis_is_next_action(&self) -> bool {
        self.analysis.running().is_none()
            && !self.imports.is_busy()
            && (self.analysis.stale || self.analysis.result.is_none())
            && self.readiness.missing_speakers.is_empty()
            && self.readiness.room_tone
            && self.project.as_ref().is_some_and(|project| {
                project.require_alignment().is_ok()
                    && project.pending_source_reviews().is_empty()
                    && project.sources.iter().all(|source| source.available)
            })
    }

    /// Whether a speaker (or room tone, `None`) has a usable example, and the way to it.
    pub(super) fn example_chip(&self, speaker: Option<SpeakerId>) -> Element<'_, Message> {
        let Some(project) = &self.project else {
            return Space::new().into();
        };
        let status =
            crate::example_status::example_status(project, speaker, self.analysis.example_report());
        let count = format!(
            "{} example{}",
            status.count,
            if status.count == 1 { "" } else { "s" }
        );
        let detail = format!("{count} · {:.1} s", status.seconds);
        // One track has nobody else to exclude, so its example is plain speech.
        let single = project.sources.len() == 1;
        let (label, hint, message, failed) = match status.state {
            ExampleState::Needed => (
                match speaker {
                    Some(_) if single => "+ Mark speech",
                    Some(_) => "+ Mark a solo moment",
                    None => "+ Room tone",
                }
                .into(),
                match speaker {
                    Some(_) if single => "Mark about 2 seconds of clear speech.",
                    Some(_) => "Mark about 2 seconds where only this speaker talks.",
                    None => "Mark a quiet moment where nobody talks.",
                }
                .into(),
                LegacyButton::MarkExample(speaker),
                false,
            ),
            ExampleState::Saved(id) => (
                if speaker.is_some() {
                    count
                } else {
                    "Room tone".into()
                },
                detail,
                LegacyButton::ShowExample(id),
                false,
            ),
            ExampleState::Usable(id) => (
                if speaker.is_some() {
                    format!("✓ {count}")
                } else {
                    "✓ Room tone".into()
                },
                detail,
                LegacyButton::ShowExample(id),
                false,
            ),
            ExampleState::Failed { id, reason } => (
                if speaker.is_some() {
                    "⚠ Fix example".into()
                } else {
                    "⚠ Fix room tone".into()
                },
                reason,
                LegacyButton::ShowExample(id),
                true,
            ),
        };
        let mut content = text(label).size(13);
        if failed {
            content = content.color(self.appearance.colors().error);
        }
        let chip: Element<'_, Message> = iced::widget::tooltip(
            button(content)
                .padding([3, 10])
                .style(secondary_button)
                .on_press(message),
            container(text(hint).size(13))
                .padding(8)
                .max_width(360)
                .style(editor_panel),
            iced::widget::tooltip::Position::Bottom,
        )
        .into();
        let Some(range) = self.suggestion(speaker) else {
            return chip;
        };
        let action = |action| LegacyButton::Suggestion(DraftExample { speaker, range }, action);
        row![
            chip,
            text(format!("Suggested {}", example_time(range.start)))
                .size(13)
                .color(self.appearance.colors().muted),
            hinted(
                inspector_icon(ToolbarIcon::Play).on_press(action(SuggestionAction::Play)),
                format!(
                    "Play the suggested moment · {}–{}",
                    example_time(range.start),
                    example_time(range.end)
                )
            ),
            hinted(
                button(text("Accept").size(13))
                    .padding([3, 10])
                    .style(secondary_button)
                    .on_press(action(SuggestionAction::Accept)),
                "Save this moment as the example. You can still resize, undo or delete it."
            ),
            hinted(
                button(text("Dismiss").size(13))
                    .padding([3, 10])
                    .style(quiet_button)
                    .on_press(action(SuggestionAction::Dismiss)),
                "Hide this suggestion and mark the example yourself."
            ),
        ]
        .spacing(6)
        .align_y(iced::Center)
        .into()
    }

    /// One line above the tracks while analysis works; nothing otherwise.
    pub(super) fn analysis_bar(&self) -> Element<'_, Message> {
        let muted = self.appearance.colors().muted;
        if let Some(run) = self.analysis.running() {
            let seconds = run.elapsed().as_secs();
            let title = if self.analysis.preview.is_some() {
                "Updating analysis"
            } else {
                "Analyzing"
            };
            row![
                text(format!("{title} · {}", run.stage()))
                    .size(13)
                    .width(Fill),
                text(format!("{}:{:02}", seconds / 60, seconds % 60))
                    .size(13)
                    .color(muted),
                button(text("Cancel analysis").size(13))
                    .padding([2, 8])
                    .style(secondary_button)
                    .on_press(LegacyButton::CancelAnalysis),
            ]
            .spacing(10)
            .align_y(iced::Center)
            .into()
        } else if let Some(stage) = self.analysis.preparation_stage() {
            text(format!("Getting ready to analyze · {stage}"))
                .size(13)
                .color(muted)
                .into()
        } else {
            Space::new().into()
        }
    }

    pub(super) fn calibration_controls(&self) -> Element<'_, Message> {
        let Some(project) = &self.project else {
            return column![].into();
        };
        let count = project.reference_labels().len();
        let arrow = if self.calibration_timing {
            "▾"
        } else {
            "▸"
        };
        let analyze: Element<'_, Message> = if self.analysis.result.is_some()
            && !self.analysis_is_next_action()
        {
            hinted(
                inspector_icon(ToolbarIcon::Refresh).on_press_maybe(
                    (!self.imports.is_busy()).then_some(LegacyButton::AnalyzeReferences),
                ),
                "Re-analyze",
            )
        } else {
            button(if self.analysis.result.is_some() {
                "Re-analyze"
            } else {
                "Analyze"
            })
            .style(if self.analysis_is_next_action() {
                primary_button
            } else {
                inspector_button
            })
            .on_press_maybe((!self.imports.is_busy()).then_some(LegacyButton::AnalyzeReferences))
            .into()
        };
        let drafts = self.analysis.draft_examples();
        let automatic = match drafts.len() {
            0 => String::new(),
            drafts => format!(" + {drafts} auto"),
        };
        let mut controls = column![
            row![
                hinted(
                    button(text(format!("{arrow}  Examples  ·  {count}{automatic}")).size(15))
                        .width(Fill)
                        .style(quiet_button)
                        .on_press(LegacyButton::CalibrationTiming(!self.calibration_timing)),
                    "Drag the ends to resize an example. Right-click to change speakers or delete."
                ),
                self.shortcut_control(
                    Command::UndoLabels,
                    inspector_icon(ToolbarIcon::Undo).on_press(LegacyButton::UndoReferences)
                ),
                self.shortcut_control(
                    Command::RedoLabels,
                    inspector_icon(ToolbarIcon::Redo).on_press(LegacyButton::RedoReferences)
                ),
            ]
            .spacing(4)
            .align_y(iced::Center),
            row![
                iced::widget::checkbox(self.analysis.auto_update())
                    .label("Auto-update")
                    .on_toggle(Message::AutoUpdate)
                    .size(16)
                    .text_size(14),
                Space::new().width(Fill),
                analyze,
            ]
            .align_y(iced::Center),
        ]
        .spacing(6);
        if !drafts.is_empty() {
            controls = controls.push(
                self.action_control(
                    Command::ConfirmExamples,
                    button(
                        text(format!(
                            "Confirm {} automatic example{}",
                            drafts.len(),
                            if drafts.len() == 1 { "" } else { "s" }
                        ))
                        .width(Fill)
                        .center(),
                    )
                    .width(Fill)
                    .style(primary_button),
                ),
            );
        }
        if let Some(health) = self.calibration_health() {
            controls = controls.push(
                text(health.summary())
                    .size(13)
                    .color(self.appearance.colors().muted),
            );
            if !health.uncertain_spots.is_empty() {
                controls = controls.push(
                    self.action_control(
                        Command::UncertainSpot,
                        button(text("Next uncertain spot").size(13))
                            .padding([3, 10])
                            .style(secondary_button),
                    ),
                );
            }
        }
        if let Some(notice) = project.calibration_notice()
            && (!project.pending_source_reviews().is_empty() || !self.readiness.analysis_matches)
        {
            controls = controls.push(
                text(notice)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        if let Some(error) = &self.calibration_error {
            controls = controls.push(
                text(format!("Example not saved: {error}"))
                    .color(self.appearance.colors().error)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        let mut examples = column![].spacing(8);
        if self.calibration_timing {
            for &draft in drafts {
                examples = examples.push(self.draft_example(draft));
            }
            if project.reference_labels().is_empty() && drafts.is_empty() {
                examples = examples.push(
                    text("No examples yet. Drag across a waveform and choose who is talking.")
                        .size(14),
                );
            }
            for label in project.reference_labels() {
                let failed = self.analysis.rejected_examples().contains(&label.id);
                let palette = self.appearance.colors();
                let duration =
                    (label.range.end - label.range.start) as f64 / TICKS_PER_SECOND as f64;
                let mut item = column![
                    row![
                        column![
                            text(example_speakers(label)).size(14),
                            text(format!(
                                "{}  ·  {duration:.2} s",
                                example_time(label.range.start)
                            ))
                            .size(13)
                            .color(palette.muted),
                        ]
                        .spacing(2)
                        .width(Fill),
                        hinted(
                            inspector_icon(ToolbarIcon::Play)
                                .on_press(LegacyButton::PlayExample(label.id)),
                            "Play example"
                        ),
                        hinted(
                            inspector_icon(ToolbarIcon::Locate)
                                .on_press(LegacyButton::ShowExample(label.id)),
                            format!(
                                "Show on timeline · {}–{}",
                                example_time(label.range.start),
                                example_time(label.range.end)
                            )
                        ),
                        hinted(
                            inspector_icon(ToolbarIcon::Delete)
                                .on_press(LegacyButton::RemoveReference(label.id)),
                            "Delete example"
                        ),
                    ]
                    .spacing(3)
                    .align_y(iced::Center)
                ]
                .spacing(4);
                if failed {
                    let reason = self
                        .analysis
                        .example_report()
                        .and_then(|report| crate::example_status::reason(report, label.id))
                        .unwrap_or_else(|| "Needs fixing".into());
                    item = item.push(text(reason).size(13).color(palette.error));
                }
                examples = examples.push(container(item).padding([4, 6]).width(Fill));
            }
        }
        controls = controls.push(crate::gui_disclosure::reveal(
            container(scrollable(examples).id("speaker-examples")).max_height(220),
            self.calibration_timing,
        ));
        controls.into()
    }

    /// One automatic example in the list, with everything the owner can do about it.
    fn draft_example(&self, draft: DraftExample) -> Element<'_, Message> {
        let DraftExample { speaker, range } = draft;
        let action = |action| LegacyButton::Suggestion(draft, action);
        let small = |label| button(text(label).size(13)).padding([3, 8]);
        let name = speaker.map_or("Room tone".into(), |id| format!("Speaker {}", id.0));
        let duration = (range.end - range.start) as f64 / TICKS_PER_SECOND as f64;
        let details = column![
            text(format!("Auto · {name}")).size(14),
            text(format!("{}  ·  {duration:.2} s", example_time(range.start)))
                .size(13)
                .color(self.appearance.colors().muted),
        ];
        let play = hinted(
            inspector_icon(ToolbarIcon::Play).on_press(action(SuggestionAction::Play)),
            "Play automatic example",
        );
        let row = row![
            hinted(
                small("Accept")
                    .style(secondary_button)
                    .on_press(action(SuggestionAction::Accept)),
                "Use only this example for this speaker, instead of the automatic ones."
            ),
            hinted(
                small("Correct")
                    .style(quiet_button)
                    .on_press(action(SuggestionAction::Correct)),
                "Save it, then drag its ends on the timeline or right-click to change the speaker."
            ),
            hinted(
                small("Dismiss")
                    .style(quiet_button)
                    .on_press(action(SuggestionAction::Dismiss)),
                "Make the draft again without this example."
            ),
        ];
        container(
            column![
                row![details.spacing(2).width(Fill), play].align_y(iced::Center),
                row.spacing(3),
            ]
            .spacing(4),
        )
        .padding([4, 6])
        .width(Fill)
        .into()
    }

    pub(super) fn source_controls(&self) -> Element<'_, Message> {
        let Some(project) = &self.project else {
            return column![].into();
        };
        let mut controls = column![
            text("Sources").size(16),
            text(project.save_destination().map_or_else(
                || "Project has not been saved to a chosen location.".into(),
                |path| format!("Project: {}{}", path.display(), if project.has_unsaved_changes() { " · Unsaved changes" } else { " · Saved" }),
            ))
            .size(12)
            .width(Fill)
            .wrapping(text::Wrapping::WordOrGlyph),
            text(format!("Local recovery: {}", project.path().display()))
                .size(12)
                .width(Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
            button("Copy project path").style(secondary_button).on_press(LegacyButton::CopyProjectPath),
            text("Original audio is read only. Keep its card or drive connected until processing finishes.").size(12),
            button("Recheck source files")
                .style(secondary_button)
                .on_press(LegacyButton::Validate),
        ]
        .spacing(8);
        if let Err(error) = project.require_alignment() {
            controls = controls
                .push(
                    text("Before Analyze: confirm the tracks share the same recording start.")
                        .size(14),
                )
                .push(
                    iced::widget::checkbox(project.supplied_alignment())
                        .label("Tracks are synchronized")
                        .on_toggle(Message::SuppliedAlignment),
                )
                .push(text(error.to_string()).size(14));
        }
        for (index, source) in project.sources.iter().enumerate() {
            let mut source_controls =
                column![text(format!("Speaker {} source", source.speaker_id.0)).size(14)]
                    .spacing(4);
            if !source.available {
                source_controls = source_controls.push(
                    button("Relink source")
                        .style(primary_button)
                        .on_press(LegacyButton::Relink(index)),
                );
            }
            if project.pending_source_reviews().contains(&source.track_id) {
                source_controls = source_controls.push(
                    button("Accept source changes")
                        .style(primary_button)
                        .on_press(LegacyButton::RebindSource(index)),
                );
            }
            if !source.available || project.pending_source_reviews().contains(&source.track_id) {
                controls = controls.push(source_controls);
            }
        }
        controls.into()
    }

    pub(super) fn export_controls(&self) -> Element<'_, Message> {
        let mut controls = column![].spacing(8);
        if let Some(percent) = self.export.render_progress() {
            controls = controls
                .push(row![
                    text("Preparing WAV files").width(Fill),
                    text(format!("{percent}%"))
                ])
                .push(progress_bar(0.0..=100.0, f32::from(percent)).girth(6))
                .push(
                    button("Cancel export")
                        .style(secondary_button)
                        .on_press(LegacyButton::Cancel),
                );
        } else {
            let available = self.export_available();
            if self.analysis.is_draft() {
                controls = controls.push(
                    text("A draft cannot be exported. Confirm its examples first.")
                        .size(13)
                        .color(self.appearance.colors().muted),
                );
            }
            controls = controls.push(
                button(text("Export WAV files").size(16).center())
                    .height(40)
                    .padding([10, 12])
                    .width(Fill)
                    .style(if available {
                        primary_button
                    } else {
                        inspector_button
                    })
                    .on_press_maybe(available.then_some(LegacyButton::Export)),
            );
        }
        if self.export.is_saving() {
            controls = controls.push(text("Checking and saving…")).push(
                button("Cancel saving")
                    .style(secondary_button)
                    .on_press(LegacyButton::Cancel),
            );
        }
        if let Some(outcome) = &self.export.outcome {
            let (heading, detail, color) = match outcome {
                Ok(destination) => (
                    "Export complete",
                    destination.display().to_string(),
                    self.appearance.colors().success,
                ),
                Err(error) => (
                    "Export not completed",
                    format!("{error}\nChoose another destination or try exporting again."),
                    self.appearance.colors().error,
                ),
            };
            controls = controls.push(
                container(
                    column![
                        text(heading).size(18).color(color),
                        text(detail).size(14).wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .width(Fill)
                .style(move |theme| container::Style {
                    background: Some(colors(theme).panel.into()),
                    border: iced::Border {
                        color,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }
        if let Some(error) = &self.export.error {
            controls = controls.push(
                container(scrollable(
                    container(
                        text(format!("Export blocked: {error}"))
                            .size(14)
                            .color(self.appearance.colors().error)
                            .width(Fill)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .width(Fill)
                    .padding(iced::Padding {
                        right: 14.0,
                        ..iced::Padding::default()
                    }),
                ))
                .max_height(100)
                .width(Fill),
            );
        }
        controls.into()
    }

    pub(super) fn export_settings_view<'a>(
        &'a self,
        dialog: &'a ExportDialog,
    ) -> Element<'a, Message> {
        let Some(project) = &self.project else {
            return iced::widget::space().into();
        };
        let mut content = column![
            text("Export audio").size(24),
            text(format!(
                "{} tracks  ·  Original sample rates",
                project.sources.len()
            ))
            .size(14)
            .color(self.appearance.colors().muted)
        ]
        .spacing(14);
        let mut tracks = column![].spacing(6);
        for (i, index) in self.export_source_order().into_iter().enumerate() {
            let source = &project.sources[index];
            tracks = tracks.push(
                row![
                    text(format!("{:02}", i + 1))
                        .size(14)
                        .color(self.appearance.colors().track(index)),
                    text(source.display_name()).size(15).width(Fill),
                    hinted(
                        text(format!("{} Hz", source.metadata.grid.sample_rate)).size(14),
                        format!("{} frames", source.metadata.grid.frame_count)
                    )
                ]
                .align_y(iced::Center)
                .spacing(12),
            );
        }
        content = content.push(
            container(tracks)
                .padding(12)
                .width(Fill)
                .style(editor_panel),
        );
        let compatible_grid = project.sources.first().is_some_and(|first| {
            project.sources.iter().all(|s| {
                s.metadata.grid == first.metadata.grid
                    && s.metadata.timing_origin == first.metadata.timing_origin
            })
        });
        let mut layouts = row![].spacing(4);
        for (label, layout) in [
            ("Separate WAV files", crate::ExportLayout::SeparateMono),
            ("One multichannel WAV", crate::ExportLayout::Multichannel),
        ] {
            let enabled = compatible_grid || layout == crate::ExportLayout::SeparateMono;
            layouts = layouts.push(
                segment(label, dialog.settings.layout == layout)
                    .on_press_maybe(enabled.then_some(LegacyButton::ExportLayout(layout))),
            );
        }
        content = content.push(text("Layout").size(18)).push(layouts);
        if !compatible_grid {
            content = content
                .push(text("Multichannel requires matching rates, lengths and timing.").size(14));
        }
        let mut formats = row![].spacing(4);
        for (label, encoding) in [
            ("Source", crate::ExportEncoding::PreserveSource),
            ("24-bit PCM", crate::ExportEncoding::Pcm24),
            ("32-bit float", crate::ExportEncoding::Float32),
        ] {
            formats = formats.push(
                segment(label, dialog.settings.encoding == encoding)
                    .on_press(LegacyButton::ExportEncoding(encoding)),
            );
        }
        let estimate = dialog
            .settings
            .estimated_audio_bytes(project)
            .map(|bytes| format!("About {:.2} MB", bytes as f64 / 1_000_000.0))
            .unwrap_or_else(|e| e.to_string());
        content = content.push(row![text("Format").size(18), hinted(ToolbarIcon::Info.view(None),
            "Source uses 32-bit float for non-WAV and 64-bit float files. Integer output uses dither except during exact silence."),
            Space::new().width(Fill), text(estimate).size(14)].spacing(8).align_y(iced::Center)).push(formats);
        let blocker = dialog.settings.validate_layout(project).err();
        if let Some(error) = &blocker {
            content = content.push(text(error.to_string()));
        }
        content = content.push(
            button(if dialog.destination.is_some() {
                "Change folder…"
            } else {
                "Choose folder…"
            })
            .style(secondary_button)
            .on_press(LegacyButton::ExportDestination),
        );
        content = content.push(
            text(dialog.destination.as_ref().map_or_else(
                || "Files go in a new CleanSlate export folder.".into(),
                |p| p.display().to_string(),
            ))
            .size(14),
        );
        for message in &self.messages {
            content = content.push(text(message).size(14));
        }
        content
            .push(
                row![
                    Space::new().width(Fill),
                    button("Cancel")
                        .style(quiet_button)
                        .on_press(LegacyButton::CancelExportDialog),
                    button("Export WAV").style(primary_button).on_press_maybe(
                        (blocker.is_none()
                            && dialog.destination.is_some()
                            && self.export_available())
                        .then_some(LegacyButton::SubmitExport)
                    )
                ]
                .spacing(12),
            )
            .into()
    }

    pub(super) fn waveform_canvas<'a>(
        &'a self,
        project: &'a Project,
        index: usize,
        cache: &'a WaveformCache,
    ) -> TimelineCanvas<'a, Message> {
        TimelineCanvas::waveform(
            cache,
            &self.timeline,
            move |event| Message::TrackTimeline(index, event),
            self.analysis
                .preview
                .as_ref()
                .map(|preview| (preview, index)),
            self.selecting_range || self.calibrating,
        )
        .with_revision(self.waveform_revision)
        .with_track(index)
        .with_display(self.waveform_display)
        .with_editing_target(self.editing_track() == Some(index))
        .with_context(move |point, time| Message::OpenTimelineMenu(index, time, point))
        .with_examples(
            project.reference_labels(),
            self.selected_example,
            self.example_draft,
            Message::Example,
        )
        .with_failed_examples(self.analysis.rejected_examples())
        .with_automatic_examples(self.analysis.draft_examples())
        .with_selection(move |start, end, point| {
            Message::CompleteTrackSelection(index, start, end, point)
        })
    }

    pub(super) fn workspace(
        &self,
        compact: bool,
        _height: f32,
        width: f32,
    ) -> Element<'_, Message> {
        let ownership_stale = self.analysis.stale;
        let ownership_states = self
            .analysis
            .result
            .as_ref()
            .and_then(|analysis| analysis.temporal.states_at(self.timeline.playhead()).ok());
        let ownership_estimates = self.analysis.result.as_ref().and_then(|analysis| {
            analysis
                .ownership
                .estimates_at(self.timeline.playhead())
                .ok()
        });
        let ownership_status = match (&self.project, &self.analysis.result, &ownership_states) {
            (Some(project), Some(_), Some(states)) => {
                let speakers = project
                    .sources
                    .iter()
                    .map(|source| source.speaker_id)
                    .collect::<Vec<_>>();
                let summary = ownership_summary(&speakers, states);
                if ownership_stale {
                    format!("Stale analysis · {summary}")
                } else {
                    summary
                }
            }
            (_, Some(_), None) => "Ownership · outside analyzed audio".into(),
            _ => "Speaker activity · run Analyze to see estimates".into(),
        };
        let welcome = self.project.is_none() && self.imports.jobs().is_empty();
        let header = row![
            column![
                text(
                    self.project
                        .as_ref()
                        .and_then(|project| project
                            .save_destination()
                            .unwrap_or(project.path())
                            .file_stem())
                        .map_or_else(
                            || "Untitled project".into(),
                            |name| name.to_string_lossy().into_owned()
                        )
                )
                .size(20)
            ]
            .extend((!welcome && !self.imports.is_busy()).then(|| {
                text(self.workspace_status())
                    .size(13)
                    .color(self.appearance.colors().muted)
                    .into()
            }))
            .spacing(2)
            .width(Fill),
            self.action_control(Command::Reference, inspector_icon(ToolbarIcon::Keyboard)),
            button("Open project").style(quiet_button).on_press_maybe(
                (!self.imports.is_busy() && !self.export.is_rendering())
                    .then_some(LegacyButton::OpenProject)
            ),
        ]
        .extend(if welcome {
            Vec::new()
        } else {
            vec![
                button("Import tracks")
                    .style(quiet_button)
                    .on_press(LegacyButton::ImportStems)
                    .into(),
                button("New project")
                    .style(quiet_button)
                    .on_press_maybe(
                        self.can_start_new_project()
                            .then_some(LegacyButton::NewProject),
                    )
                    .into(),
                self.action_control(Command::SaveProject, button("Save").style(quiet_button)),
                self.action_control(
                    Command::SaveProjectAs,
                    button("Save as…").style(quiet_button),
                ),
            ]
        })
        .push(
            self.shortcut_control(
                Command::Menu,
                button("Menu")
                    .style(secondary_button)
                    .on_press(LegacyButton::Menu),
            ),
        )
        .spacing(12)
        .align_y(iced::Center);

        let mut timeline_content = column![].spacing(6).height(Fill);
        if self.imports.jobs().iter().any(|job| !job.accepted) {
            let mut banner = row![].spacing(12).align_y(iced::Center);
            if let Some(job) = self
                .imports
                .jobs()
                .iter()
                .find(|job| !job.accepted && job.events.is_some())
            {
                banner = banner.push(hinted(
                    text(job.status.split(" · ").next().unwrap_or_default()).size(15),
                    self.workspace_status(),
                ));
                if let Some(percent) = job.stage_percent {
                    banner = banner
                        .push(
                            progress_bar(0.0..=100.0, f32::from(percent))
                                .girth(6)
                                .length(Fill),
                        )
                        .push(text(format!("{percent}%")).size(14));
                } else {
                    banner = banner.push(Space::new().width(Fill));
                }
            } else {
                banner = banner.push(text("Pending tracks").width(Fill));
            }
            timeline_content = timeline_content.push(
                container(
                    banner.push(hinted(
                        button("Cancel all")
                            .style(quiet_button)
                            .on_press(LegacyButton::CancelPendingImports),
                        "Pending tracks are excluded from Save, Analyze and Export.",
                    )),
                )
                .padding([6, 12])
                .width(Fill)
                .style(editor_panel),
            );
        }
        if let Some(error) = &self.appearance_error {
            timeline_content =
                timeline_content.push(text(error).size(14).color(self.appearance.colors().error));
        }
        if self.project.is_some() || !self.imports.jobs().is_empty() {
            timeline_content = timeline_content.push(
                container(
                    canvas(
                        TimelineCanvas::ruler(
                            &self.timeline,
                            self.selecting_range || self.calibrating,
                            Message::Timeline,
                        )
                        .with_revision(self.waveform_revision),
                    )
                    .width(Fill)
                    .height(28),
                )
                .padding([0, 12]),
            );
            for (lane, (accepted, pending)) in self.import_display_rows().into_iter().enumerate() {
                if let Some((job_index, channel)) = pending {
                    let job = &self.imports.jobs()[job_index];
                    let id = job.id;
                    let mut actions = row![
                        text(job.sources[channel].display_name()).size(14),
                        Space::new().width(Fill),
                        text(if job.ready.is_some() {
                            "Ready"
                        } else if job.events.is_some() {
                            "Preparing"
                        } else if job.error.is_some() {
                            "Failed"
                        } else {
                            "Queued"
                        })
                        .size(14)
                    ]
                    .spacing(8);
                    if job.error.is_some() {
                        actions = actions.push(
                            button("Retry")
                                .style(primary_button)
                                .on_press(LegacyButton::RetryImport(id)),
                        );
                    }
                    actions = actions.push(
                        button(if job.error.is_some() {
                            "Remove"
                        } else {
                            "Cancel"
                        })
                        .style(secondary_button)
                        .on_press(LegacyButton::RemoveImport(id)),
                    );
                    let mut content = column![actions].spacing(6);
                    if let Some(error) = &job.error {
                        content = content.push(
                            text(error)
                                .size(14)
                                .color(self.appearance.colors().error)
                                .width(Fill)
                                .wrapping(text::Wrapping::WordOrGlyph),
                        );
                    }
                    content = content.push(
                        canvas(
                            TimelineCanvas::waveform(
                                &job.waveforms[channel],
                                &self.timeline,
                                Message::Timeline,
                                None,
                                false,
                            )
                            .with_track(lane)
                            .with_display(self.waveform_display)
                            .with_revision(self.waveform_revision),
                        )
                        .width(Fill)
                        .height(Fill),
                    );
                    timeline_content = timeline_content.push(
                        container(content)
                            .padding(4)
                            .height(Length::FillPortion(1))
                            .width(Fill)
                            .style(editor_panel),
                    );
                    continue;
                }
                let (Some(project), Some(index)) = (&self.project, accepted) else {
                    continue;
                };
                let Some(source) = project.sources.get(index) else {
                    continue;
                };
                let filename = source.display_name();
                let mut short_name = filename.chars().take(24).collect::<String>();
                if filename.chars().count() > 24 {
                    short_name.push('…');
                }
                let title: Element<'_, Message> = if let Some((editing, name)) =
                    &self.track_name_draft
                    && *editing == index
                {
                    let mut editor = column![
                        row![
                            text_input("Track name", name)
                                .id("track-name")
                                .size(14)
                                .padding([4, 6])
                                .on_input(Message::TrackName)
                                .on_submit(Message::SaveTrackName)
                                .width(280),
                            button(text("Save").size(14))
                                .style(primary_button)
                                .on_press(LegacyButton::SaveTrackName),
                            button(text("Cancel").size(14))
                                .style(secondary_button)
                                .on_press(LegacyButton::CancelTrackName),
                        ]
                        .spacing(8)
                        .align_y(iced::Center)
                    ]
                    .spacing(4);
                    if !self.messages.is_empty() {
                        editor = editor.push(
                            text(self.messages.join("\n"))
                                .size(13)
                                .color(self.appearance.colors().error),
                        );
                    }
                    editor.into()
                } else {
                    iced::widget::tooltip(
                        button(
                            text(short_name)
                                .size(16)
                                .font(iced::Font {
                                    weight: iced::font::Weight::Semibold,
                                    ..iced::Font::DEFAULT
                                })
                                .color(self.appearance.colors().text),
                        )
                        .style(button::text)
                        .padding([3, 6])
                        .on_press(LegacyButton::EditTrackName(index)),
                        text(format!("Click to rename · {}", source.path.display())).size(14),
                        iced::widget::tooltip::Position::Bottom,
                    )
                    .into()
                };
                let palette = self.appearance.colors();
                let badge = container(
                    text(format!("{:02}", source.speaker_id.0))
                        .size(14)
                        .color(palette.surface),
                )
                .padding([3, 7])
                .style(move |_| container::Style {
                    background: Some(palette.track(index).into()),
                    border: iced::border::rounded(6),
                    ..Default::default()
                });
                let mut header = row![
                    badge,
                    title,
                    button(
                        text(if self.audition.is_soloed(index) {
                            "Solo · on"
                        } else {
                            "Solo"
                        })
                        .size(14)
                    )
                    .style(if self.audition.is_soloed(index) {
                        selected_button
                    } else {
                        secondary_button
                    })
                    .selected(self.audition.is_soloed(index))
                    .on_press(LegacyButton::SoloTrack(index)),
                    self.example_chip(Some(source.speaker_id)),
                    text(if self.editing_track() == Some(index) {
                        "Editing"
                    } else {
                        ""
                    })
                    .size(12)
                    .color(self.appearance.colors().muted),
                    Space::new().width(Fill),
                ]
                .spacing(8)
                .align_y(iced::Center);
                if !source.available {
                    header = header.push(text("Missing source").size(14));
                }
                if project.pending_source_reviews().contains(&source.track_id) {
                    header = header.push(text("Review source").size(14));
                }
                let mut moving_meter: Option<Element<'_, Message>> = None;
                if let Some(estimates) = &ownership_estimates
                    && let Some(estimate) = estimates
                        .iter()
                        .find(|estimate| estimate.track == source.track_id)
                {
                    let state = self.analysis.result.as_ref().and_then(|analysis| {
                        let index = analysis
                            .temporal
                            .tracks
                            .iter()
                            .position(|track| *track == source.track_id)?;
                        ownership_states.as_ref()?.get(index).copied()
                    });
                    let (label, color) = match state {
                        Some(crate::TemporalTrackState::Owned) => {
                            ("Active", self.appearance.colors().success)
                        }
                        Some(crate::TemporalTrackState::Absent) => {
                            ("Inactive", self.appearance.colors().muted)
                        }
                        _ => ("Uncertain", self.appearance.colors().warning),
                    };
                    let meter_label = format!(
                        "{}{label} · {}",
                        if ownership_stale { "Stale · " } else { "" },
                        estimate
                            .probability
                            .map_or_else(|| "unresolved".into(), |p| format!("{:.0}%", p * 100.0))
                    );
                    let probability = estimate.probability.unwrap_or(0.0);
                    let meter = move || {
                        column![
                            text(meter_label.clone()).size(14),
                            progress_bar(0.0..=1.0, probability)
                                .girth(8)
                                .style(move |theme| iced::widget::progress_bar::Style {
                                    bar: color.into(),
                                    ..iced::widget::progress_bar::primary(theme)
                                }),
                        ]
                        .spacing(3)
                        .width(170)
                    };
                    if self.meters_at_playhead {
                        moving_meter = Some(
                            responsive(move |size| {
                                let x = self
                                    .timeline
                                    .x_for_sample(self.timeline.playhead(), size.width);
                                row![
                                    Space::new().width(ownership_meter_left(x, size.width, 170.0)),
                                    meter(),
                                ]
                                .into()
                            })
                            .height(30)
                            .into(),
                        );
                    } else {
                        header = header.push(meter());
                    }
                }
                let waveform: Element<'_, Message> = self.waveforms.get(index).map_or_else(
                    || {
                        container(text("Waveform loading…"))
                            .height(Fill)
                            .center_y(Fill)
                            .into()
                    },
                    |cache| {
                        canvas(self.waveform_canvas(project, index, cache))
                            .width(Fill)
                            .height(Fill)
                            .into()
                    },
                );
                let mut track_content = column![header].spacing(3).height(Fill);
                if let Some(meter) = moving_meter {
                    track_content = track_content.push(meter);
                }
                track_content = track_content.push(waveform);
                timeline_content = timeline_content.push(
                    container(track_content)
                        .padding(4)
                        .height(Length::FillPortion(1))
                        .width(Fill)
                        .style(move |theme| {
                            let mut style = editor_panel(theme);
                            if self.editing_track() == Some(index) {
                                style.border.color = colors(theme).focus;
                                style.border.width = 2.0;
                            }
                            style
                        }),
                );
            }
        }

        if self.project.is_none() {
            let page = if welcome {
                let mut start = column![
                    ToolbarIcon::Meters { at_playhead: false }
                        .view(Some(self.appearance.colors().focus)),
                    text("Drop your speaker tracks").size(26),
                    text("One file per mic, or one multichannel WAV")
                        .size(15)
                        .color(self.appearance.colors().muted),
                    button("Import tracks")
                        .style(primary_button)
                        .padding([10, 24])
                        .on_press(LegacyButton::ImportStems)
                ]
                .width(Fill)
                .align_x(iced::Center)
                .spacing(16);
                for message in self.messages.iter().chain(self.appearance_error.iter()) {
                    start = start.push(text(message).size(14));
                }
                column![
                    header,
                    container(
                        container(scrollable(start).width(Fill).height(Length::Shrink))
                            .max_width(620)
                            .padding(48)
                            .style(editor_panel)
                    )
                    .center_x(Fill)
                    .center_y(Fill)
                ]
            } else {
                for message in &self.messages {
                    timeline_content = timeline_content.push(
                        text(message)
                            .size(14)
                            .width(Fill)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    );
                }
                column![header, timeline_content]
            };
            return crate::gui_controls::focus_scope(
                container(page.spacing(12))
                    .padding(12)
                    .width(Fill)
                    .height(Fill),
                self.workspace_input_active(),
            );
        }
        let tracks: Element<'_, Message> = timeline_content.into();
        let locked = self.playback_scroll == PlaybackScroll::Locked;
        let catch_up = self.playback_scroll == PlaybackScroll::Page;
        let meter_control = self.action_control(
            Command::Meters,
            button(toolbar_label(
                ToolbarIcon::Meters {
                    at_playhead: self.meters_at_playhead,
                },
                "Meters",
            ))
            .padding([6, 8])
            .height(34)
            .style(|theme, status| flat_button(theme, status, false))
            .hover_outline(false),
        );
        let mut waveform_modes = row![].spacing(4).align_y(iced::Center);
        for mode in [
            timeline_canvas::WaveformDisplay::Original,
            timeline_canvas::WaveformDisplay::Processed,
            timeline_canvas::WaveformDisplay::Both,
        ] {
            let selected = self.waveform_display == mode;
            let control = button(container(ToolbarIcon::Waveform(mode).view(None)).center(Fill))
                .width(32)
                .height(30)
                .padding(5)
                .style(move |theme, status| flat_button(theme, status, selected))
                .hover_outline(false)
                .selected(selected)
                .on_press(LegacyButton::WaveformDisplay(mode));
            waveform_modes = waveform_modes.push(
                iced::widget::tooltip(
                    control,
                    container(text(format!("{mode} waveform")).size(13))
                        .padding(8)
                        .style(editor_panel),
                    iced::widget::tooltip::Position::Bottom,
                )
                .delay(Duration::from_millis(600))
                .snap_within_viewport(true),
            );
        }
        let timeline = column![
            row![
                text("Timeline").size(16).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::with_name("Segoe UI") }),
                Space::new().width(Fill),
                self.action_control(Command::CatchUp,
                    button(container(ToolbarIcon::CatchUp.view(None)).center(Fill))
                        .padding(6).width(34).height(34)
                        .style(move |theme, status| flat_button(theme, status, catch_up))
                        .hover_outline(false).selected(catch_up)),
                self.action_control(Command::Lock,
                    button(toolbar_label(ToolbarIcon::Lock { locked }, "Lock"))
                        .padding([6, 8]).height(34)
                        .style(move |theme, status| flat_button(theme, status, locked))
                        .hover_outline(false).selected(locked)),
                self.action_control(Command::Center,
                    button(toolbar_label(ToolbarIcon::Center, "Center"))
                        .padding([6, 8]).height(34)
                        .style(|theme, status| flat_button(theme, status, false))
                        .hover_outline(false)),
                meter_control,
                Space::new().width(12),
                waveform_modes,
            ].spacing(8).align_y(iced::Center),
            row![
                // The room-tone chip moves to the sound dock with the layout redesign.
                self.example_chip(None),
                iced::widget::tooltip(
                    text("Drag to mark speech")
                        .size(14).color(self.appearance.colors().muted),
                    container(text("Click to seek. Drag to label speech or room tone.\nWheel to zoom. Ctrl-wheel or middle-drag to pan.\nWhile locked, release a middle-drag to set the new lock position.").size(14))
                        .padding(12).style(editor_panel),
                    iced::widget::tooltip::Position::Bottom,
                ),
            ].spacing(12).align_y(iced::Center),
            self.analysis_bar(),
            tracks,
        ]
        .spacing(10)
        .width(Fill)
        .height(Fill);
        let setup_required = self.project.as_ref().is_some_and(|project| {
            project.require_alignment().is_err()
                || !project.pending_source_reviews().is_empty()
                || project.sources.iter().any(|source| !source.available)
        });
        let preview_state: Option<Element<'_, Message>> = if self.analysis.running().is_some() {
            // The bar above the tracks shows progress.
            None
        } else if self.imports.is_busy() {
            Some(
                inspector_heading("Importing tracks")
                    .color(self.appearance.colors().muted)
                    .width(Fill)
                    .into(),
            )
        } else if let Some(error) = &self.analysis.error {
            let mut failed = column![
                text(format!("Preview failed: {error}"))
                    .size(14)
                    .color(self.appearance.colors().error)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph)
            ]
            .spacing(6)
            .width(Fill);
            let rejected = self.analysis.rejected_examples();
            for label in self.project.iter().flat_map(|project| {
                project
                    .reference_labels()
                    .iter()
                    .filter(|label| rejected.contains(&label.id))
            }) {
                failed = failed.push(
                    row![
                        text(format!(
                            "{} · {}–{}",
                            example_speakers(label),
                            example_time(label.range.start),
                            example_time(label.range.end)
                        ))
                        .size(14)
                        .width(Fill)
                        .wrapping(text::Wrapping::WordOrGlyph),
                        button(text("Show").size(14))
                            .style(button::text)
                            .on_press(LegacyButton::ShowExample(label.id)),
                        button(text("Delete").size(14))
                            .style(button::text)
                            .on_press(LegacyButton::RemoveReference(label.id)),
                    ]
                    .spacing(5)
                    .align_y(iced::Alignment::Center),
                );
            }
            Some(failed.into())
        } else if setup_required {
            Some(
                inspector_heading("Sources need review")
                    .color(self.appearance.colors().warning)
                    .width(Fill)
                    .into(),
            )
        } else if self.analysis.stale {
            Some(
                text("Analysis needs updating")
                    .color(self.appearance.colors().warning)
                    .font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..iced::Font::with_name("Segoe UI")
                    })
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            )
        } else if self.analysis.is_draft() {
            Some(
                text("Draft from automatic examples")
                    .font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..iced::Font::with_name("Segoe UI")
                    })
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            )
        } else if self.analysis.preview.is_some() {
            Some(
                row![
                    container(Space::new().width(5).height(5)).style(|theme| container::Style {
                        background: Some(colors(theme).success.into()),
                        border: iced::Border {
                            radius: 3.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    text("Ready").size(14).color(self.appearance.colors().muted),
                    Space::new().width(Fill),
                    button(
                        text(if self.analysis_details_open {
                            "Details ▾"
                        } else {
                            "Details ▸"
                        })
                        .size(13)
                    )
                    .style(quiet_button)
                    .on_press_maybe(
                        self.analysis
                            .timings
                            .as_ref()
                            .map(|_| LegacyButton::AnalysisDetails(!self.analysis_details_open))
                    ),
                ]
                .spacing(8)
                .align_y(iced::Center)
                .into(),
            )
        } else {
            Some(
                text("Ready to add examples")
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            )
        };
        let parameters = &self.preview_parameters;
        let mut setup = column![
            button(if setup_required {
                "Sources · needs review ▾"
            } else if self.setup_details {
                "Sources ▾"
            } else {
                "Sources ▸"
            })
            .style(quiet_button)
            .on_press(LegacyButton::SetupDetails(!self.setup_details))
        ]
        .spacing(12);
        setup = setup.push(crate::gui_disclosure::reveal(
            self.source_controls(),
            self.setup_details || setup_required,
        ));
        let attenuation = row![
            self.sound_dial(SoundParameter::Attenuation, 96.0),
            column![
                inspector_heading("Attenuation"),
                self.sound_value(SoundParameter::Attenuation, ""),
                row![
                    button(text(if parameters.mute { "Mute: on" } else { "Mute" }).size(13))
                        .style(if parameters.mute {
                            selected_button
                        } else {
                            inspector_button
                        })
                        .selected(parameters.mute)
                        .on_press(LegacyButton::Mute),
                    hinted(
                        inspector_icon(ToolbarIcon::Reset)
                            .on_press(LegacyButton::ResetSound(SoundParameter::Attenuation)),
                        "Reset attenuation"
                    ),
                ]
                .spacing(6),
            ]
            .spacing(6)
            .width(Fill),
        ]
        .spacing(14)
        .align_y(iced::Center);
        let transitions = column![
            row![
                inspector_heading("Sound"),
                Space::new().width(Fill),
                self.action_control(
                    Command::SoundPresets,
                    button("Presets…").style(inspector_button)
                ),
                self.action_control(Command::UndoSound, inspector_icon(ToolbarIcon::Undo)),
                self.action_control(Command::RedoSound, inspector_icon(ToolbarIcon::Redo)),
            ]
            .spacing(4)
            .align_y(iced::Center),
            attenuation,
            self.timing_control(SoundParameter::Lead, "Full before speech"),
            self.timing_control(SoundParameter::Open, "Fade to full"),
            self.timing_control(SoundParameter::Close, "Fade down"),
            self.timing_control(SoundParameter::Gap, "Ignore gaps <"),
        ]
        .spacing(12);
        let mut inspector_header = column![].spacing(6).width(Fill).padding(iced::Padding {
            left: 2.0,
            right: 14.0,
            ..iced::Padding::default()
        });
        if let Some(state) = preview_state {
            inspector_header = inspector_header.push(state);
        }
        if self.imports.is_busy()
            || self.analysis.preview.is_none()
            || self.analysis.stale
            || self.analysis.is_draft()
            || setup_required
            || self.analysis.error.is_some()
            || self.analysis.running().is_some()
        {
            inspector_header = inspector_header.push(
                text(self.next_action())
                    .size(14)
                    .color(self.appearance.colors().muted)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        if self.analysis.preview.is_some()
            && !self.analysis.stale
            && self.analysis.running().is_none()
            && let Some(details) = &self.analysis.timings
        {
            let mut timings = column![].spacing(4);
            for (index, (label, seconds)) in details.iter().enumerate() {
                if index == 1 {
                    timings = timings.push(iced::widget::rule::horizontal(1));
                }
                timings = timings.push(
                    row![
                        text(*label).size(13).width(Fill),
                        text(format!("{seconds:.1} s")).size(13),
                    ]
                    .spacing(12),
                );
            }
            inspector_header = inspector_header.push(crate::gui_disclosure::reveal(
                timings,
                self.analysis_details_open,
            ));
        }
        let mut inspector_status = column![
            container(scrollable(inspector_header))
                .max_height(if self.analysis_details_open {
                    230
                } else if compact {
                    110
                } else {
                    150
                })
                .width(Fill)
        ]
        .spacing(6);
        if !self.messages.is_empty() {
            let updates = self.messages.iter().rev().fold(
                column![].spacing(6).width(Fill).padding(iced::Padding {
                    left: 2.0,
                    right: 14.0,
                    ..iced::Padding::default()
                }),
                |updates, message| {
                    updates.push(
                        text(message)
                            .size(13)
                            .width(Fill)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    )
                },
            );
            inspector_status = inspector_status.push(
                container(scrollable(updates).id("inspector-feedback"))
                    .max_height(if compact { 52 } else { 72 })
                    .width(Fill),
            );
        }
        let body = column![
            self.calibration_controls(),
            iced::widget::rule::horizontal(1),
            transitions,
            iced::widget::rule::horizontal(1),
            setup,
        ]
        .spacing(18)
        .padding(iced::Padding {
            left: 2.0,
            right: 14.0,
            ..iced::Padding::default()
        });
        let inspector_content: Element<'_, Message> = if compact {
            column![
                row![
                    inspector_status.width(Fill),
                    container(self.export_controls()).width(220),
                ]
                .spacing(12)
                .align_y(iced::Top),
                iced::widget::rule::horizontal(1),
                scrollable(body).height(Fill),
            ]
            .spacing(10)
            .height(240)
            .into()
        } else {
            column![
                inspector_status,
                iced::widget::rule::horizontal(1),
                scrollable(body).height(Fill),
                iced::widget::rule::horizontal(1),
                self.export_controls(),
            ]
            .spacing(12)
            .height(Fill)
            .into()
        };
        let inspector = container(inspector_content)
            .padding(16)
            .width(if compact { Fill } else { Length::Fixed(340.0) })
            .style(editor_panel);
        let can_audition = self.analysis.preview.is_some()
            || self.audition.mode == AuditionMode::Original && self.readiness.original_playback;
        let can_stop = self.audition.is_playing()
            || self.audition.is_waiting()
            || self.audition.is_preparing();
        let playback_icon = if self.audition.reference_paused() == Some(false) {
            ToolbarIcon::Pause
        } else {
            ToolbarIcon::Play
        };
        let mut timestamp = column![text(format!(
            "{:02}:{:06.3}",
            self.timeline.playhead() / TICKS_PER_SECOND / 60,
            (self.timeline.playhead() % (TICKS_PER_SECOND * 60)) as f64 / TICKS_PER_SECOND as f64
        ))];
        if let Some(status) = self.audition.status().or_else(|| {
            self.audition
                .is_preparing()
                .then_some("Preparing playback…")
        }) {
            timestamp = timestamp.push(text(status).size(13));
        }
        let playback = row![
            self.shortcut_control(
                Command::Start,
                button(
                    container(ToolbarIcon::Previous.view(Some(self.appearance.colors().text)))
                        .center(Fill)
                )
                .width(40)
                .height(36)
                .style(secondary_button)
                .on_press(LegacyButton::Previous)
            ),
            self.shortcut_control(
                if self.reference_menu.is_some() {
                    Command::Loop
                } else {
                    Command::Play
                },
                button(
                    container(playback_icon.view(Some(if can_audition {
                        self.appearance.colors().action_text
                    } else {
                        self.appearance.colors().disabled
                    })))
                    .center(Fill)
                )
                .width(40)
                .height(36)
                .style(primary_button)
                .on_press_maybe(can_audition.then_some(LegacyButton::Audition))
            ),
            self.shortcut_control(
                Command::Play,
                button(
                    container(ToolbarIcon::Stop.view(Some(if can_stop {
                        self.appearance.colors().text
                    } else {
                        self.appearance.colors().disabled
                    })))
                    .center(Fill)
                )
                .width(40)
                .height(36)
                .style(secondary_button)
                .on_press_maybe(can_stop.then_some(LegacyButton::Stop))
            ),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let mut listening_modes = row![].spacing(2).align_y(iced::Center);
        for (command, mode, label, message) in [
            (
                Command::Original,
                AuditionMode::Original,
                "Original",
                LegacyButton::Original,
            ),
            (
                Command::Processed,
                AuditionMode::Processed,
                "Processed",
                LegacyButton::Processed,
            ),
            (
                Command::Removed,
                AuditionMode::Removed,
                "Removed",
                LegacyButton::Removed,
            ),
        ] {
            let selected = self.audition.mode == mode;
            let enabled = mode == AuditionMode::Original || self.analysis.preview.is_some();
            listening_modes = listening_modes.push(
                self.shortcut_control(
                    command,
                    button(text(label).size(14).font(iced::Font {
                        weight: if selected {
                            iced::font::Weight::Semibold
                        } else {
                            iced::font::Weight::Normal
                        },
                        ..iced::Font::with_name("Segoe UI")
                    }))
                    .width(98)
                    .height(34)
                    .style(move |theme, status| flat_button(theme, status, selected))
                    .hover_outline(false)
                    .selected(selected)
                    .on_press_maybe(enabled.then_some(message)),
                ),
            );
        }
        let listening = row![
            listening_modes,
            text(format!("Monitor {:+.1} dB", self.audition.monitor_db)),
            slider(-24.0..=6.0, self.audition.monitor_db, Message::MonitorGain)
                .step(1.0_f32)
                .width(120),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let transport: Element<'_, Message> = if width < 1400.0 {
            column![
                row![
                    container(timestamp).width(Fill),
                    playback,
                    Space::new().width(Fill)
                ]
                .align_y(iced::Center),
                container(listening).center_x(Fill),
            ]
            .spacing(10)
            .into()
        } else {
            row![
                container(timestamp).width(Fill),
                playback,
                container(listening).align_right(Fill)
            ]
            .spacing(16)
            .align_y(iced::Center)
            .into()
        };
        let editor: Element<'_, Message> = if compact {
            column![timeline, inspector].spacing(12).height(Fill).into()
        } else {
            row![timeline, inspector].spacing(12).height(Fill).into()
        };

        let ownership_monitor = row![
            text(ownership_status).size(16).width(Fill),
            hinted(
                ToolbarIcon::Info.view(Some(self.appearance.colors().muted)),
                "Bars estimate speaker activity, not volume. Red shading shows reduced volume."
            ),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let base: Element<'_, Message> =
            container(column![header, editor, ownership_monitor, transport].spacing(12))
                .padding(12)
                .width(Fill)
                .height(Fill)
                .into();
        let base = crate::gui_controls::focus_scope(base, self.workspace_input_active());
        let Some(point) = self.reference_menu.map(|(_, point)| point) else {
            return base;
        };
        let overlay = responsive(move |size| {
            let mut menu = column![
                text("Who is talking?").size(16),
                text("None selected = room tone").size(14),
                text(format!(
                    "{} Clear · {} Save · Enter also confirms · Esc Cancel",
                    self.shortcuts.hint(Command::ClearSpeakers),
                    self.shortcuts.hint(Command::SaveExample)
                ))
                .size(13),
                text(format!(
                    "{} Pause / resume · Stop ends audition",
                    self.shortcuts.hint(Command::Loop)
                ))
                .size(13)
            ]
            .spacing(6);
            if let Some(project) = &self.project {
                for (index, source) in project.sources.iter().enumerate() {
                    let speaker = source.speaker_id;
                    let choice = iced::widget::checkbox(self.reference_speakers.contains(&speaker))
                        .label(format!("Speaker {}", speaker.0))
                        .on_toggle(move |active| Message::ReferenceSpeaker(speaker, active));
                    // Only the first eight speakers have a shortcut.
                    let choice: Element<'_, Message> = match Command::speaker(index) {
                        Some(command) => row![
                            container(text(self.shortcuts.hint(command)).size(13))
                                .padding(4)
                                .style(editor_panel),
                            self.shortcut_control(command, choice)
                        ]
                        .spacing(8)
                        .align_y(iced::Center)
                        .into(),
                        None => choice.into(),
                    };
                    menu = menu.push(choice);
                }
                menu = menu.push(
                    row![
                        self.shortcut_control(
                            Command::SaveExample,
                            button(if self.selected_example.is_some() {
                                "Save changes"
                            } else {
                                "Save example"
                            })
                            .style(primary_button)
                            .on_press(LegacyButton::ContextReference(
                                self.reference_speakers.clone(),
                                false
                            ))
                        ),
                        button("Stop")
                            .style(secondary_button)
                            .on_press(LegacyButton::Stop),
                        button("Cancel")
                            .style(secondary_button)
                            .on_press(LegacyButton::DismissReferenceMenu)
                    ]
                    .spacing(8),
                );
                if let Some(id) = self.selected_example {
                    menu = menu.push(
                        text(
                            "Drag the left or right handle on the waveform to adjust this example.",
                        )
                        .size(14),
                    );
                    menu = menu.push(
                        button("Delete example")
                            .style(secondary_button)
                            .on_press(LegacyButton::RemoveReference(id)),
                    );
                }
            }
            if let Some(status) = self.audition.status() {
                menu = menu.push(text(status).size(14));
            } else if self.audition.reference_paused() == Some(true) {
                menu = menu.push(
                    text(format!(
                        "Audition paused · {} resumes",
                        self.shortcuts.hint(Command::Loop)
                    ))
                    .size(14),
                );
            } else if !self.audition.is_playing()
                && let Some(error) = self.messages.first()
            {
                menu = menu.push(text(error).size(14));
            }
            if let Some(error) = &self.calibration_error {
                menu = menu.push(text(format!("Example not saved: {error}")).size(14));
                if !self.reference_conflicts().is_empty() {
                    menu = menu.push(
                        button("Replace conflicting examples")
                            .style(primary_button)
                            .on_press(LegacyButton::ContextReference(
                                self.reference_speakers.clone(),
                                true,
                            )),
                    );
                }
            }
            let panel = container(menu)
                .padding(10)
                .width(320.0_f32.min(size.width))
                .style(editor_panel);
            let positioned =
                iced::widget::float(opaque(panel)).translate(move |bounds, viewport| {
                    iced::Vector::new(
                        point.x.clamp(
                            viewport.x,
                            (viewport.x + viewport.width - bounds.width).max(viewport.x),
                        ) - bounds.x,
                        point.y.clamp(
                            viewport.y,
                            (viewport.y + viewport.height - bounds.height).max(viewport.y),
                        ) - bounds.y,
                    )
                });
            opaque(
                mouse_area(container(positioned).width(Fill).height(Fill))
                    .on_press(Message::DismissReferenceMenu)
                    .on_right_press(Message::DismissReferenceMenu)
                    .on_scroll(|_| Message::DismissReferenceMenu),
            )
        });
        stack![base, overlay].into()
    }
}
