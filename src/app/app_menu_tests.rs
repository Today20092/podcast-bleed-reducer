use super::*;

#[test]
fn purchase_dialog_preserves_work_and_reports_preference_and_browser_failures() {
    let dir =
        std::env::temp_dir().join(format!("cleanslate-purchase-dialog-{}", std::process::id()));
    let path = dir.join("preferences.json");
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = CleanSlateApp {
        preferences_path: Some(path.clone()),
        ..Default::default()
    };
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(menu_action(6));
    assert_eq!(app.app_dialog, Some(AppDialog::Support));
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    let _ = app.update(Message::LinkOpened(
        AppLink::Purchase,
        Err("No browser".into()),
    ));
    assert!(
        app.app_feedback
            .as_ref()
            .unwrap()
            .contains(AppLink::Purchase.url())
    );
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Enter),
        keyboard::Modifiers::empty(),
    ));
    assert!(app.app_dialog.is_none());
    app.collect_saves(true);
    assert_eq!(appearance::load_support_intro(&path), (Some(true), None));
    let _ = app.update(Message::InvokeAction(Command::Support));
    let _ = app.update(Message::HideSupportIntro(false));
    let _ = app.update(Message::CloseHelp);
    app.collect_saves(true);
    assert_eq!(appearance::load_support_intro(&path), (Some(false), None));
    std::fs::write(&path, "{").unwrap();
    let _ = app.update(Message::Support);
    let _ = app.update(Message::CloseHelp);
    app.collect_saves(true);
    assert!(app.app_dialog.is_none());
    assert!(
        app.appearance_error
            .as_ref()
            .unwrap()
            .contains("could not be saved")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn purchase_dialog_keyboard_reopens_from_about_and_honors_dismissal_choice() {
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::About);
    let tab = || {
        Message::KeyPressed(
            keyboard::Key::Named(keyboard::key::Named::Tab),
            keyboard::Modifiers::empty(),
        )
    };
    let enter = || {
        Message::KeyPressed(
            keyboard::Key::Named(keyboard::key::Named::Enter),
            keyboard::Modifiers::empty(),
        )
    };
    let _ = app.update(tab());
    let _ = app.update(tab());
    let _ = app.update(enter());
    assert_eq!(app.app_dialog, Some(AppDialog::Support));
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Tab),
        keyboard::Modifiers::SHIFT,
    ));
    assert_eq!(app.support_selected, 4);
    let _ = app.update(enter());
    assert!(!app.hide_support_intro);
    assert_eq!(AppLink::Purchase.url(), "https://ko-fi.com/ayoubab1");
    assert_eq!(
        AppLink::Sponsor.url(),
        "https://github.com/sponsors/Today20092"
    );
    for appearance in [Appearance::Dark, Appearance::Light] {
        app.appearance = appearance;
        let _ = app.view();
    }
}

#[test]
fn purchase_message_startup_follows_persisted_dismissal_across_restarts() {
    let dir = std::env::temp_dir().join(format!(
        "cleanslate-purchase-startup-{}",
        std::process::id()
    ));
    let path = dir.join("preferences.json");
    let _ = std::fs::remove_dir_all(&dir);
    let start = || {
        let mut app = CleanSlateApp::default();
        app.load_preferences(path.clone());
        app
    };
    let enter = || {
        Message::KeyPressed(
            keyboard::Key::Named(keyboard::key::Named::Enter),
            keyboard::Modifiers::empty(),
        )
    };
    // First launch: shown, Don't show again preselected, Continue focused.
    let mut app = start();
    assert_eq!(app.app_dialog, Some(AppDialog::Support));
    assert!(app.hide_support_intro && app.appearance_error.is_none());
    let _ = app.update(enter());
    app.collect_saves(true);
    assert!(app.app_dialog.is_none());
    // Second launch: suppressed; Menu reopens it and unchecking persists.
    let mut app = start();
    assert!(app.app_dialog.is_none());
    let _ = app.update(menu_action(6));
    for _ in 0..4 {
        let _ = app.update(Message::KeyPressed(
            keyboard::Key::Named(keyboard::key::Named::ArrowDown),
            keyboard::Modifiers::empty(),
        ));
    }
    let _ = app.update(enter());
    assert!(!app.hide_support_intro);
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Escape),
        keyboard::Modifiers::empty(),
    ));
    app.collect_saves(true);
    assert_eq!(start().app_dialog, Some(AppDialog::Support));
    // Invalid or unreadable preferences never block startup with the message.
    for invalid in [r#"{"hide_support_intro":1}"#, "{"] {
        std::fs::write(&path, invalid).unwrap();
        let app = start();
        assert!(app.app_dialog.is_none());
        assert!(app.appearance_error.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn purchase_destinations_match_readme_and_github_funding() {
    let readme = include_str!("../../README.md");
    let funding = include_str!("../../.github/FUNDING.yml");
    let site = include_str!("../../site/src/data/site.ts");
    for link in [AppLink::Purchase, AppLink::Sponsor] {
        assert!(readme.contains(link.url()), "{}", link.url());
        assert!(site.contains(link.url()), "{}", link.url());
    }
    assert!(funding.contains("ko_fi: ayoubab1"));
    assert!(funding.contains("github: [Today20092]"));
    assert!(AppLink::Purchase.url().ends_with("/ayoubab1"));
    assert!(AppLink::Sponsor.url().ends_with("/Today20092"));
}

#[test]
fn version_copy_is_allowlisted_and_failures_stay_actionable() {
    assert_eq!(
        version_info("1.2.3", None, "windows", "x86_64"),
        "CleanSlate 1.2.3\nPlatform: windows (x86_64)"
    );
    assert_eq!(
        version_info("1.2.3", Some("abc123"), "linux", "aarch64"),
        "CleanSlate 1.2.3\nBuild: abc123\nPlatform: linux (aarch64)"
    );
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::About);
    let _ = app.update(Message::CopyVersion);
    let request = app.copy_request.as_ref().unwrap().clone();
    let _ = app.update(Message::VersionInfoReady(
        request.clone(),
        "Observed report".into(),
    ));
    let _ = app.update(Message::VersionCopied(request, false));
    assert!(app.app_feedback.as_ref().unwrap().contains("manually"));
    assert!(app.copy_request.is_none());
    let _ = app.update(Message::CopyVersion);
    let request = app.copy_request.as_ref().unwrap().clone();
    let _ = app.update(Message::VersionCopied(request, true));
    assert_eq!(
        app.app_feedback.as_deref(),
        Some("Version information copied.")
    );
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::Menu);
    let _ = app.update(Message::LinkOpened(
        AppLink::ReportBug,
        Err("No browser".into()),
    ));
    assert!(
        app.app_feedback
            .as_ref()
            .unwrap()
            .contains("https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose")
    );
}

#[test]
fn closing_about_before_copy_finishes_does_not_disable_future_copy() {
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::About);
    let _ = app.update(Message::CopyVersion);
    let request = app.copy_request.as_ref().unwrap().clone();
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::KeyboardShortcuts);
    let _ = app.update(Message::VersionCopied(request, false));
    assert!(app.copy_request.is_none());
    assert!(app.shortcuts_open);
}

#[test]
fn copied_version_report_includes_observed_graphics_and_explicit_unavailable_fields() {
    let report = version_info_with_graphics(
        version_info("1.2.3", None, "windows", "x86_64"),
        "Direct3D12\r\n",
        "Example Adapter",
        Some(1.25),
    );
    assert_eq!(
        report,
        "CleanSlate 1.2.3\nPlatform: windows (x86_64)\nGraphics backend: Direct3D12\nGraphics adapter: Example Adapter\nWindow scale: 1.25x\nDisplay refresh: unavailable (current GUI API)"
    );
    let unavailable = version_info_with_graphics(
        version_info("1.2.3", None, "windows", "x86_64"),
        "",
        "C:/Users/private/session.wav",
        Some(f32::NAN),
    );
    assert!(unavailable.contains("Graphics backend: unavailable"));
    assert!(unavailable.contains("Graphics adapter: unavailable"));
    assert!(unavailable.contains("Window scale: unavailable"));
    assert!(!unavailable.contains("private"));
    assert!(!unavailable.contains("session.wav"));
}

#[test]
fn late_clipboard_reply_cannot_finish_a_reopened_about_copy() {
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::About);
    let _ = app.update(Message::CopyVersion);
    let first = app.copy_request.as_ref().unwrap().clone();
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::About);
    let _ = app.update(Message::CopyVersion);
    let second = app.copy_request.as_ref().unwrap().clone();
    let stale = app.update(Message::VersionInfoReady(
        first.clone(),
        "Old report".into(),
    ));
    assert_eq!(
        stale.units(),
        0,
        "a stale report attempted a clipboard write"
    );
    let _ = app.update(Message::VersionCopied(first, true));
    assert!(
        app.copy_request
            .as_ref()
            .is_some_and(|request| Arc::ptr_eq(request, &second))
    );
    assert!(app.version_details.is_none());
    let _ = app.update(Message::VersionInfoReady(
        second.clone(),
        "Current observed report".into(),
    ));
    assert_eq!(
        app.version_details.as_deref(),
        Some("Current observed report")
    );
    let _ = app.update(Message::VersionCopied(second, true));
    assert!(app.copy_request.is_none());
    assert_eq!(
        app.app_feedback.as_deref(),
        Some("Version information copied.")
    );
}

#[test]
fn copied_hardware_fields_cannot_hide_paths_or_exceed_the_report_bound() {
    let report = version_info_with_graphics(
        "CleanSlate test".into(),
        "C:\u{0}/Users/private/session.wav",
        &"δ".repeat(400),
        None,
    );
    assert_eq!(
        report,
        format!(
            "CleanSlate test\nGraphics backend: unavailable\nGraphics adapter: {}\nWindow scale: unavailable\nDisplay refresh: unavailable (current GUI API)",
            "δ".repeat(160),
        ),
    );
}

#[test]
fn menu_reuses_reference_and_about_keyboard_owns_navigation() {
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Character("m".into()),
        keyboard::Modifiers::ALT,
    ));
    assert!(app.menu_open);
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::ArrowDown),
        keyboard::Modifiers::empty(),
    ));
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Enter),
        keyboard::Modifiers::empty(),
    ));
    assert!(app.shortcuts_open && !app.menu_open);
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::About);
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Character("f".into()),
        keyboard::Modifiers::empty(),
    ));
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Tab),
        keyboard::Modifiers::empty(),
    ));
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Enter),
        keyboard::Modifiers::empty(),
    ));
    assert!(app.app_dialog.is_none());
    assert_eq!(
        AppLink::Help.url(),
        "https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/editor-workflow.md"
    );
    assert_eq!(
        AppLink::GitHub.url(),
        "https://github.com/Today20092/podcast-bleed-reducer"
    );
}

#[test]
fn menu_routes_settings_and_restores_workspace_without_edits() {
    let mut app = CleanSlateApp::default();
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::Menu);
    let _ = app.update(Message::KeyPressed(
        keyboard::Key::Named(keyboard::key::Named::Enter),
        keyboard::Modifiers::empty(),
    ));
    assert_eq!(app.app_dialog, Some(AppDialog::Settings));
    let _ = app.update(Message::Timeline(TimelineEvent::Select(3, 4)));
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    let _ = app.update(Message::CloseHelp);
    assert!(app.app_dialog.is_none());
    assert_eq!(app.timeline.selection(), Some((1, 2)));
}

#[test]
fn menu_outside_click_dismisses_without_editing_the_workspace() {
    let mut app = CleanSlateApp::default();
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::Menu);
    let messages = {
        let mut content = app.view();
        let mut tree = iced::advanced::widget::Tree::new(content.as_widget());
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            iced::Font::DEFAULT,
            iced::Pixels(16.0),
        ));
        let viewport = iced::Rectangle::with_size(iced::Size::new(1024.0, 768.0));
        let layout = content.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport.size()),
        );
        let mut messages = Vec::new();
        content.as_widget_mut().update(
            &mut tree,
            &iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
            iced::advanced::Layout::new(&layout),
            iced::mouse::Cursor::Available(iced::Point::new(4.0, 4.0)),
            &renderer,
            &mut iced::advanced::clipboard::Null,
            &mut iced::advanced::Shell::new(&mut messages),
            &viewport,
        );
        messages
    };
    assert_eq!(
        messages.len(),
        1,
        "outside click must only dismiss the menu"
    );
    assert!(matches!(messages[0], Message::CloseHelp));
    for message in messages {
        let _ = app.update(message);
    }
    assert!(!app.menu_open);
    assert_eq!(app.timeline.selection(), Some((1, 2)));
}
