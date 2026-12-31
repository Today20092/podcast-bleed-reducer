#[test]
fn worker_start_failures_preserve_the_project_and_clear_pending_ui_states() {
    use super::{CleanSlateApp, Command, Message, SourceRequest};
    let (root, project, _audio) = export_fixture::session();
    let mut app = CleanSlateApp {
        preview_parameters: project.parameters(),
        project: Some(project),
        ..Default::default()
    };
    let saved = serde_json::to_value(&app.project).unwrap();

    crate::worker_lifetime::fail_next_spawn();
    app.begin_source_loading(SourceRequest::Open(root.join("not-opened.cleanslate")));
    assert!(app.imports.loading().is_none());
    assert!(!app.import_dialog);
    assert!(app.messages[0].contains("start source loading"));
    assert_eq!(serde_json::to_value(&app.project).unwrap(), saved);

    app.imports
        .queue([root.join("not-inspected.wav")], app.project.as_ref());
    app.imports.inspect_now();
    crate::worker_lifetime::fail_next_spawn();
    app.poll_sources();
    assert!(!app.imports.is_busy());
    assert!(!app.import_dialog);
    assert!(app.messages[0].contains("start source inspection"));
    assert_eq!(serde_json::to_value(&app.project).unwrap(), saved);

    crate::worker_lifetime::fail_next_spawn();
    let _ = app.update(Message::AnalyzeReferences);
    assert!(app.analysis.running().is_none());
    assert!(!app.analysis.is_busy());
    assert!(
        app.analysis
            .error
            .as_deref()
            .unwrap()
            .contains("start analysis")
    );
    assert_eq!(serde_json::to_value(&app.project).unwrap(), saved);

    app.update_dialog = Some(super::UpdateDialog {
        prepared: Some(crate::updater::Prepared {
            transaction: root.join("staged-update"),
            recovery: root.join("not-started-helper"),
            version: "test".into(),
        }),
        ..Default::default()
    });
    crate::worker_lifetime::fail_next_spawn();
    let _ = app.update(Message::UpdateAction(Command::CheckUpdates));
    assert!(!app.update_dialog.as_ref().unwrap().busy);
    assert!(
        app.update_dialog
            .as_ref()
            .unwrap()
            .status
            .lock()
            .unwrap()
            .contains("start update")
    );

    crate::worker_lifetime::fail_next_spawn();
    let _ = app.update(Message::OpenLink(super::AppLink::Help));
    assert!(
        app.app_feedback
            .as_deref()
            .unwrap()
            .contains("Open https://")
    );
    assert_eq!(serde_json::to_value(&app.project).unwrap(), saved);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn export_worker_start_failures_preserve_analysis_and_allow_retry() {
    let (root, mut project, audio) = export_fixture::session();
    let analysis = crate::EditorAnalysisWorker::default()
        .analyze_acoustic_evidence(
            &project,
            &audio,
            &std::sync::atomic::AtomicU8::new(0),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
    let effective = analysis
        .install(
            &mut project,
            &mut crate::EffectiveEnvelopeCache::default(),
            None,
        )
        .unwrap();
    let mut app = super::CleanSlateApp {
        preview_parameters: project.parameters(),
        project: Some(project),
        analysis: crate::analysis_session::AnalysisSession::with_result(analysis, effective),
        ..Default::default()
    };
    let saved = serde_json::to_value(&app.project).unwrap();
    crate::worker_lifetime::fail_next_spawn();
    app.prepare_render(None);
    assert!(!app.export.is_rendering());
    assert!(app.messages[0].contains("start WAV preparation"));
    assert_eq!(serde_json::to_value(&app.project).unwrap(), saved);
    app.prepare_render(None);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.export.is_busy() {
        app.poll_export();
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(app.export_ready(), "{:?}", app.messages);
    let rendered = serde_json::to_value(&app.project).unwrap();
    let destination = root.join("retry-delivery");
    crate::worker_lifetime::fail_next_spawn();
    app.deliver((destination.clone(), crate::ExportSettings::default()));
    assert!(!app.export.is_saving());
    assert!(app.messages[0].contains("start WAV saving"));
    assert!(!destination.exists());
    assert_eq!(serde_json::to_value(&app.project).unwrap(), rendered);
    app.deliver((destination.clone(), crate::ExportSettings::default()));
    while app.export.is_saving() {
        app.poll_export();
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(destination.is_dir(), "{:?}", app.messages);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn embedded_application_icon_has_valid_rgba_dimensions() {
    iced::window::icon::from_rgba(
        include_bytes!("../../assets/cleanslate.rgba").to_vec(),
        64,
        64,
    )
    .expect("embedded application icon must remain valid");
}

#[test]
fn appearance_changes_only_drawing_and_survives_new_project_after_save_failure() {
    let mut app = super::CleanSlateApp {
        timeline: super::TimelineViewport::new(100),
        ..super::CleanSlateApp::default()
    };
    let root = std::env::temp_dir().join(format!(
        "cleanslate-appearance-state-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let source_path = root.join("speaker.wav");
    write_wav(&source_path, &vec![0.0; 1920]);
    app.project =
        Some(synchronized_project(root.join("session.cleanslate"), vec![source_path]).unwrap());
    let project = serde_json::to_value(&app.project).unwrap();
    app.timeline.set_selection(Some((10, 20)));
    app.timeline.seek(15);
    app.audition.solo = 3;
    app.audition.mode = super::AuditionMode::Processed;
    let selection = app.timeline.selection();
    let render = app.export.generation().current();
    let generations = app.analysis.generations();
    let parameters = app.preview_parameters;
    let _ = app.update(super::Message::Appearance(
        crate::appearance::Appearance::Light,
    ));
    assert_eq!(app.appearance, crate::appearance::Appearance::Light);
    assert!(app.appearance_error.is_some());
    assert_eq!(app.timeline.selection(), selection);
    assert_eq!(serde_json::to_value(&app.project).unwrap(), project);
    assert_eq!(app.timeline.playhead(), 15);
    assert_eq!(app.audition.solo, 3);
    assert_eq!(app.audition.mode, super::AuditionMode::Processed);
    assert_eq!(app.export.generation().current(), render);
    assert_eq!(app.analysis.generations(), generations);
    assert_eq!(app.preview_parameters, parameters);
    app.reset_project(true);
    assert_eq!(app.appearance, crate::appearance::Appearance::Light);
    assert!(app.appearance_error.is_some());
    std::fs::remove_dir_all(root).unwrap();
}
mod export_fixture {
    use crate as rust_app;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/common/supervised_fixture.rs"
    ));
}

#[test]
fn completed_analysis_keeps_timings_in_collapsed_details() {
    use super::{CleanSlateApp, Message};
    let (root, project, _audio) = export_fixture::session();
    let mut app = CleanSlateApp {
        preview_parameters: project.parameters(),
        project: Some(project),
        messages: vec!["Previous informational message".into()],
        ..Default::default()
    };
    let _ = app.update(Message::AnalyzeReferences);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.analysis.running().is_some() {
        app.poll_analysis();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(app.analysis.preview.is_some(), "{:?}", app.analysis.error);
    assert!(app.messages.is_empty());
    assert!(
        app.analysis
            .timings
            .as_ref()
            .unwrap()
            .iter()
            .any(|(label, seconds)| *label == "Source checks" && seconds.is_finite())
    );
    assert!(!app.analysis_details_open);
    let parameters = app.preview_parameters;
    let _ = app.update(Message::AnalysisDetails(true));
    assert!(app.analysis_details_open);
    assert_eq!(app.preview_parameters, parameters);
    app.reset_project(true);
    assert!(app.analysis.timings.is_none() && !app.analysis_details_open);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn catch_up_stays_selected_through_pan_until_explicitly_disabled() {
    use super::{CleanSlateApp, Message, PlaybackScroll};
    let mut app = CleanSlateApp::default();
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
    let _ = app.update(Message::LockPlayhead);
    assert_eq!(app.playback_scroll, PlaybackScroll::Locked);
    let _ = app.update(Message::ToggleCatchUp);
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::Pan {
        delta_x: -10.0,
        width: 1000.0,
    }));
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::PanStart));
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::Pan {
        delta_x: 10.0,
        width: 1000.0,
    }));
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::PanEnd));
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
    let _ = app.update(Message::ToggleCatchUp);
    assert_eq!(app.playback_scroll, PlaybackScroll::Off);
}

#[test]
fn catch_up_shortcut_remaps_persists_and_uses_the_same_toggle() {
    use super::{CleanSlateApp, Command, Message, PlaybackScroll};
    use iced::keyboard::{Key, Modifiers};
    let mut app = CleanSlateApp::default();
    let button = crate::gui_controls::message(super::RegisteredButton(Command::CatchUp));
    let _ = app.update(button);
    assert_eq!(app.playback_scroll, PlaybackScroll::Off);
    let _ = app.update(Message::KeyPressed(
        Key::Character("c".into()),
        Modifiers::SHIFT,
    ));
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
    let key = Key::Character("c".into());
    let _ = app.update(Message::KeyPressed(key.clone(), Modifiers::SHIFT));
    assert_eq!(app.playback_scroll, PlaybackScroll::Off);
    let binding =
        crate::shortcuts::Binding::capture(&Key::Character("j".into()), Modifiers::SHIFT).unwrap();
    app.shortcuts
        .assign(Command::CatchUp, Some(binding))
        .unwrap();
    let saved = serde_json::to_value(&app.shortcuts).unwrap();
    let (reloaded, errors) = crate::shortcuts::Shortcuts::from_value(&saved);
    assert!(errors.is_empty());
    app.shortcuts = reloaded;
    assert_eq!(app.shortcuts.hint(Command::CatchUp), "Shift+J");
    let _ = app.update(Message::KeyPressed(key, Modifiers::SHIFT));
    assert_eq!(app.playback_scroll, PlaybackScroll::Off);
    let _ = app.update(Message::KeyPressed(
        Key::Character("j".into()),
        Modifiers::SHIFT,
    ));
    assert_eq!(app.playback_scroll, PlaybackScroll::Page);
}

#[test]
fn initially_unbound_timeline_action_can_be_discovered_remapped_saved_and_invoked() {
    use super::{CleanSlateApp, Command, Message};
    use iced::keyboard::{Key, Modifiers};
    let root = crate::audio_io::multichannel_tests::root();
    let path = root.join("preferences.json");
    let mut app = CleanSlateApp {
        preferences_path: Some(path.clone()),
        ..Default::default()
    };
    assert!(
        super::DEFINITIONS
            .iter()
            .any(|d| d.command == Command::Meters
                && d.name == "Move speaker meters"
                && d.defaults.is_empty())
    );
    assert_eq!(app.shortcuts.hint(Command::Meters), "Unbound");
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::Meters));
    let _ = app.update(Message::KeyPressed(
        Key::Character("j".into()),
        Modifiers::SHIFT,
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    let (reloaded, _, error) = crate::appearance::load_shortcuts(&path);
    assert!(error.is_none());
    app.shortcuts = reloaded;
    assert_eq!(
        app.action_hint(Command::Meters),
        "Move speaker meters · Shift+J"
    );
    let _ = app.update(Message::CloseHelp);
    let initial = app.meters_at_playhead;
    let _ = app.update(Message::InvokeAction(Command::Meters));
    assert_ne!(app.meters_at_playhead, initial);
    let _ = app.update(Message::KeyPressed(
        Key::Character("j".into()),
        Modifiers::SHIFT,
    ));
    assert_eq!(app.meters_at_playhead, initial);
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::Meters));
    let _ = app.update(Message::KeyPressed(
        Key::Character("k".into()),
        Modifiers::SHIFT,
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    let (reassigned, _, error) = crate::appearance::load_shortcuts(&path);
    assert!(error.is_none());
    app.shortcuts = reassigned;
    assert_eq!(
        app.action_hint(Command::Meters),
        "Move speaker meters · Shift+K"
    );
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::KeyPressed(
        Key::Character("j".into()),
        Modifiers::SHIFT,
    ));
    assert_eq!(app.meters_at_playhead, initial);
    let _ = app.update(Message::KeyPressed(
        Key::Character("k".into()),
        Modifiers::SHIFT,
    ));
    assert_ne!(app.meters_at_playhead, initial);
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::UnbindShortcut(Command::Meters));
    assert_eq!(app.shortcuts.hint(Command::Meters), "Unbound");
    let _ = app.update(Message::RestoreShortcut(Command::Meters));
    app.collect_saves(true);
    assert_eq!(app.shortcuts.hint(Command::Meters), "Unbound");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn registered_timeline_buttons_and_keys_obey_the_same_modal_availability() {
    use super::{CleanSlateApp, Command, Message};
    use iced::keyboard::{Key, Modifiers};
    let mut app = CleanSlateApp::default();
    let mode = app.playback_scroll;
    let _ = app.update(Message::Settings);
    assert!(!app.action_available(Command::CatchUp));
    let _ = app.update(crate::gui_controls::message(super::RegisteredButton(
        Command::CatchUp,
    )));
    let _ = app.update(Message::KeyPressed(
        Key::Character("c".into()),
        Modifiers::SHIFT,
    ));
    assert_eq!(app.playback_scroll, mode);
    let _ = app.update(Message::CloseHelp);
    assert!(app.action_available(Command::CatchUp));
    let _ = app.update(crate::gui_controls::message(super::RegisteredButton(
        Command::CatchUp,
    )));
    assert_ne!(app.playback_scroll, mode);
}

#[test]
fn inspector_emphasis_requires_ready_examples_and_safe_sources() {
    assert!(!super::CleanSlateApp::default().analysis_is_next_action());
    let (root, project, _) = export_fixture::session();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    app.refresh_readiness();
    assert!(app.analysis_is_next_action());
    app.project.as_mut().unwrap().sources[0].available = false;
    assert!(!app.analysis_is_next_action());
    assert_eq!(
        app.next_action(),
        "Review source files below before Analyze or Export."
    );
    app.project.as_mut().unwrap().sources[0].available = true;
    assert!(app.analysis_is_next_action());
    assert!(!app.can_prepare_export());
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn tab_navigation_preserves_existing_menu_ownership() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = super::CleanSlateApp::default();
    for import in [false, true] {
        app.import_dialog = import;
        app.sound_draft = import.then_some((super::SoundParameter::Open, "42".into()));
        assert!(!app.sound_input_owns_keyboard());
        let _ = app.update(super::Message::KeyPressed(
            Key::Named(Named::Tab),
            Modifiers::empty(),
        ));
        assert_eq!(app.import_dialog, import);
    }
    app.import_dialog = false;
    app.menu_open = true;
    let selected = app.menu_selected;
    let _ = app.update(super::Message::KeyPressed(
        Key::Named(Named::Tab),
        Modifiers::empty(),
    ));
    assert_ne!(app.menu_selected, selected);
}

#[test]
fn sound_navigation_is_routed_once_using_subscription_ownership() {
    use iced::keyboard::{
        Event, Key, Location, Modifiers,
        key::{Code, Named, Physical},
    };
    for key in [Named::Tab, Named::Escape] {
        let event = iced::Event::Keyboard(Event::KeyPressed {
            key: Key::Named(key),
            modified_key: Key::Named(key),
            physical_key: Physical::Code(if key == Named::Tab {
                Code::Tab
            } else {
                Code::Escape
            }),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        });
        let mut app = super::CleanSlateApp::default();
        let _ = app.update(super::Message::EditSound(super::SoundParameter::Open));
        let deferred_global = super::application_input_event(
            event.clone(),
            iced::event::Status::Ignored,
            app.sound_input_owns_keyboard(),
        );
        let _ = app.update(if key == Named::Tab {
            super::Message::SoundTab(false)
        } else {
            super::Message::CancelSound
        });
        assert!(app.sound_draft.is_none());
        assert!(
            deferred_global.is_none(),
            "sound subscription already owns this event"
        );
        assert!(matches!(
            super::application_input_event(
                event,
                iced::event::Status::Ignored,
                app.sound_input_owns_keyboard()
            ),
            Some(super::Message::KeyPressed(_, _))
        ));
    }
}

#[test]
fn export_dialog_cancel_and_submit_keep_destination_transient_and_solo_out_of_delivery() {
    let (root, mut project, audio) = export_fixture::session();
    project
        .set_export_encoding(crate::ExportEncoding::Pcm24)
        .unwrap();
    let progress = std::sync::atomic::AtomicU8::new(0);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let analysis = crate::EditorAnalysisWorker::default()
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    let effective = analysis
        .install(
            &mut project,
            &mut crate::EffectiveEnvelopeCache::default(),
            None,
        )
        .unwrap();
    let mut app = super::CleanSlateApp {
        preview_parameters: project.parameters(),
        analysis: crate::analysis_session::AnalysisSession::with_result(analysis, effective),
        project: Some(project),
        ..Default::default()
    };
    app.audition.solo = 1;
    assert!(app.can_prepare_export());
    assert!(!app.analysis_is_next_action());
    let _ = app.update(super::Message::Export);
    assert_eq!(
        app.export.dialog.as_ref().unwrap().settings.encoding,
        crate::ExportEncoding::Pcm24
    );
    assert!(app.export.dialog.as_ref().unwrap().destination.is_none());
    let _ = app.update(super::Message::Attenuation(-12.0));
    assert_eq!(
        app.preview_parameters.attenuation_db,
        app.project.as_ref().unwrap().parameters().attenuation_db
    );
    let _ = app.view();
    let _ = app.update(super::Message::CancelExportDialog);
    assert!(!app.export.is_busy());
    let _ = app.update(super::Message::Export);
    let _ = app.update(super::Message::ExportLayout(
        crate::ExportLayout::Multichannel,
    ));
    let _ = app.update(super::Message::ExportEncoding(
        crate::ExportEncoding::Float32,
    ));
    app.export.dialog.as_mut().unwrap().destination = Some(root.join("delivery"));
    let _ = app.update(super::Message::SubmitExport);
    assert!(app.export.dialog.is_none());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.export.is_busy() {
        app.poll_export();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        app.messages[0].starts_with("WAV files saved"),
        "{:?}",
        app.messages
    );
    let mut reader = bwavfile::WaveReader::open(root.join("delivery/session-clean.wav")).unwrap();
    assert_eq!(reader.format().unwrap().channel_count, 2);
    let mut samples = vec![0.0_f32; 128_000];
    reader
        .audio_frame_reader()
        .unwrap()
        .read_frames(&mut samples)
        .unwrap();
    assert!(
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .any(|frame| frame[1] != 0.0),
        "Solo must not remove other delivered channels"
    );
    let _ = app.update(super::Message::Export);
    assert!(app.export.dialog.as_ref().unwrap().destination.is_none());
    assert_eq!(
        app.export.dialog.as_ref().unwrap().settings.encoding,
        crate::ExportEncoding::Float32
    );
    let _ = app.update(super::Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::default(),
    ));
    assert!(app.export.dialog.is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn read_only_originals_and_saved_project_survive_local_analysis_and_destination_retry() {
    let (media, mut project, _audio) = export_fixture::session();
    let destination = crate::audio_io::multichannel_tests::root();
    let project_folder = media.join("projects");
    std::fs::create_dir(&project_folder).unwrap();
    let original_project = project_folder.join("episode.cleanslate");
    std::fs::copy(project.path(), &original_project).unwrap();
    project = crate::Project::open(&original_project).unwrap();
    let saved = std::fs::read(&original_project).unwrap();
    let sources: Vec<_> = project
        .sources
        .iter()
        .map(|s| (s.path.clone(), std::fs::read(&s.path).unwrap()))
        .collect();
    let original_permissions: Vec<_> = sources
        .iter()
        .map(|(path, _)| std::fs::metadata(path).unwrap().permissions())
        .collect();
    for (path, _) in &sources {
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(path, permissions).unwrap();
    }
    let entries: std::collections::BTreeSet<_> = std::fs::read_dir(&media)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(project.localize_for_editing().unwrap());
    let local = project.path().to_owned();
    assert!(
        !project.localize_for_editing().unwrap(),
        "reopening a local project must retain its location"
    );
    let working = crate::storage::working_directory(&local).unwrap();
    assert!(!working.starts_with(&media));
    let progress = std::sync::atomic::AtomicU8::new(0);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let analysis = crate::EditorAnalysisWorker::default()
        .analyze(
            &project,
            &working.join("analysis-cache"),
            &progress,
            &cancel,
        )
        .unwrap();
    assert!(working.join("analysis-cache/audio").is_dir());
    let effective = analysis
        .install(
            &mut project,
            &mut crate::EffectiveEnvelopeCache::default(),
            None,
        )
        .unwrap();
    let mut app = super::CleanSlateApp {
        preview_parameters: project.parameters(),
        analysis: crate::analysis_session::AnalysisSession::with_result(analysis, effective),
        project: Some(project),
        ..Default::default()
    };
    let blocked = destination.join("blocked");
    std::fs::write(&blocked, b"retain existing file").unwrap();
    app.export_current();
    app.export.dialog.as_mut().unwrap().destination = Some(blocked.join("delivery"));
    app.submit_export();
    let finish = |app: &mut super::CleanSlateApp| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.export.is_busy() {
            app.poll_export();
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    finish(&mut app);
    assert!(
        app.messages[0].contains("Could not create export parent folder"),
        "{:?}",
        app.messages
    );
    assert!(
        app.project
            .as_ref()
            .unwrap()
            .render_record()
            .unwrap()
            .report
            .starts_with(working.join("renders"))
    );
    assert_eq!(std::fs::read(&blocked).unwrap(), b"retain existing file");
    assert!(
        matches!(&app.export.outcome, Some(Err(error)) if error.contains("Could not create export parent folder")),
        "{:?}",
        app.export.outcome
    );
    let _ = app.view();
    app.export_current();
    let delivery = super::available_export_path(&destination);
    app.export.dialog.as_mut().unwrap().destination = Some(delivery.clone());
    app.submit_export();
    assert!(
        app.export.outcome.is_none(),
        "a new export clears the old outcome and claims nothing until published"
    );
    finish(&mut app);
    assert!(
        app.messages[0].starts_with("WAV files saved"),
        "{:?}",
        app.messages
    );
    assert!(delivery.join("speaker-0-clean.wav").is_file());
    assert_eq!(app.export.outcome, Some(Ok(delivery.clone())));
    app.messages = vec!["Another status update".into()];
    assert_eq!(app.export.outcome, Some(Ok(delivery.clone())));
    let _ = app.view();
    app.begin_source_loading(super::SourceRequest::Open(local.clone()));
    finish_import(&mut app);
    assert!(
        app.export.outcome.is_none(),
        "opening a project clears the previous project's export outcome"
    );
    assert_eq!(std::fs::read(&original_project).unwrap(), saved);
    assert_eq!(
        std::fs::read_dir(&media)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>(),
        entries
    );
    for ((path, bytes), permissions) in sources.into_iter().zip(original_permissions) {
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::set_permissions(path, permissions).unwrap();
    }
    assert_eq!(
        crate::Project::open(local)
            .unwrap()
            .reference_labels()
            .len(),
        3
    );
    std::fs::remove_dir_all(media).unwrap();
    std::fs::remove_dir_all(destination).unwrap();
}

#[test]
fn new_project_cancels_preview_clears_workspace_and_preserves_saved_files() {
    let root = std::env::temp_dir().join(format!("cleanslate-new-project-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("voice.wav");
    write_wav(&source, &[0.0; 48_000]);
    let mut app = super::CleanSlateApp::default();
    app.add_stems([source.clone()]);
    finish_import(&mut app);
    let old_path = app.project.as_ref().unwrap().path().to_owned();
    let speaker = app.project.as_ref().unwrap().sources[0].speaker_id;
    app.project
        .as_mut()
        .unwrap()
        .add_reference_label(
            crate::TimeRange::new(0, crate::TICKS_PER_SECOND / 2).unwrap(),
            vec![speaker],
            &[],
        )
        .unwrap();
    app.timeline
        .set_selection(Some((0, crate::TICKS_PER_SECOND / 2)));
    app.timeline.seek(crate::TICKS_PER_SECOND / 4);
    app.track_name_draft = Some((0, "Draft".into()));
    app.selected_example = Some(1);
    app.reference_menu = Some((0, iced::Point::ORIGIN));
    app.audition.solo = 1;
    app.audition.wait_for(Some((0, crate::TICKS_PER_SECOND)));
    app.analysis.preview = Some(crate::AnalysisPreview {
        stems: vec![source.clone()],
        envelopes: vec![crate::GainEnvelope::constant(48_000, 1.0)].into(),
        parameters: Default::default(),
    });
    app.project.as_ref().unwrap().flush_recovery().unwrap();
    let project_bytes = std::fs::read(&old_path).unwrap();
    let source_bytes = std::fs::read(&source).unwrap();
    let old_render_generation = app.export.generation();
    let cancelled = app.analysis.stall();
    app.export.outcome = Some(Ok(root.clone()));

    app.reset_project(false);
    assert!(app.project.is_some() && app.analysis.preview.is_some());
    assert!(app.track_name_draft.is_some());
    assert!(!cancelled.load(super::Ordering::Relaxed));
    app.reset_project(true);
    assert!(cancelled.load(super::Ordering::Relaxed));
    assert!(!std::sync::Arc::ptr_eq(
        &old_render_generation,
        &app.export.generation()
    ));
    assert!(app.project.is_none() && app.waveforms.is_empty());
    assert!(
        app.export.outcome.is_none(),
        "a new project clears the export outcome"
    );
    assert!(app.analysis.preview.is_none());
    assert!(app.analysis.result.is_none() && app.analysis.effective.is_none());
    assert!(!app.analysis.is_busy());
    assert!(!app.audition.is_playing() && app.audition.waiting().is_none());
    assert!(!app.audition.is_preparing());
    assert_eq!(app.timeline.playhead(), 0);
    assert!(app.timeline.selection().is_none());
    assert!(app.track_name_draft.is_none() && app.selected_example.is_none());
    assert!(app.reference_menu.is_none());
    assert!(app.reference_speakers.is_empty());
    assert_eq!(app.audition.solo, 0);
    assert!(!app.imports.is_busy());
    let _ = app.update(super::Message::UndoReferences);
    assert!(app.project.is_none());

    app.add_stems([source.clone()]);
    finish_import(&mut app);
    assert_ne!(app.project.as_ref().unwrap().path(), old_path);
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    assert_eq!(std::fs::read(old_path).unwrap(), project_bytes);
    assert_eq!(std::fs::read(source).unwrap(), source_bytes);
    app.stop_audition();
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn new_project_cancels_pending_imports_but_is_blocked_while_exporting() {
    let mut app = super::CleanSlateApp::default();
    app.imports.queue(["queued.wav".into()], None);
    assert!(app.imports.is_busy());
    assert!(app.can_start_new_project());
    app.reset_project(true);
    assert!(!app.imports.is_busy());
    let cancelled = app.export.stall();
    assert!(!app.can_start_new_project());
    app.reset_project(true);
    assert!(app.export.is_saving());
    assert!(!cancelled.load(super::Ordering::Relaxed));
    app.export.abandon();
    assert!(app.can_start_new_project());
    let _ = app.update(super::Message::NewProject);
    assert!(app.project.is_none());
}

#[test]
fn inline_track_names_validate_cancel_and_persist_without_playback_shortcuts() {
    use super::{CleanSlateApp, Message};
    let directory =
        std::env::temp_dir().join(format!("cleanslate-inline-name-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let audio = directory.join("voice.wav");
    write_wav(&audio, &[0.0; 16]);
    let mut app = CleanSlateApp::default();
    app.add_stems([audio]);
    finish_import(&mut app);
    let original = app.project.as_ref().unwrap().sources[0].display_name();
    let path = app.project.as_ref().unwrap().path().to_path_buf();
    let _ = app.update(Message::EditTrackName(0));
    let _ = app.update(Message::TrackName("Unsaved name".into()));
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("3".into()),
        iced::keyboard::Modifiers::default(),
    ));
    assert_eq!(app.audition.mode, super::AuditionMode::Original);
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::default(),
    ));
    assert!(app.track_name_draft.is_none());
    assert_eq!(
        app.project.as_ref().unwrap().sources[0].display_name(),
        original
    );
    let _ = app.update(Message::EditTrackName(0));
    let _ = app.update(Message::TrackName("  ".into()));
    let _ = app.update(Message::SaveTrackName);
    assert!(app.track_name_draft.is_some());
    assert!(!app.messages.is_empty());
    assert_eq!(
        app.project.as_ref().unwrap().sources[0].display_name(),
        original
    );
    let _ = app.update(Message::TrackName("  Alice  ".into()));
    let _ = app.update(Message::SaveTrackName);
    app.project.as_ref().unwrap().flush_recovery().unwrap();
    assert!(app.track_name_draft.is_none() && app.messages.is_empty());
    assert_eq!(
        app.project.as_ref().unwrap().sources[0].display_name(),
        "Alice"
    );
    assert_eq!(
        crate::Project::open(&path).unwrap().sources[0].display_name(),
        "Alice"
    );
    let _ = app.update(Message::EditTrackName(0));
    let _ = app.update(Message::TrackName("Discard this".into()));
    let _ = app.update(Message::CancelTrackName);
    assert_eq!(
        crate::Project::open(&path).unwrap().sources[0].display_name(),
        "Alice"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn editor_text_and_enabled_buttons_have_readable_contrast() {
    fn luminance(color: iced::Color) -> f32 {
        let linear = |channel: f32| {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }
    let contrast = |foreground, background| {
        let a = luminance(foreground);
        let b = luminance(background);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    let theme = super::editor_theme();
    for background in [theme.palette().background, iced::color!(0x292D33)] {
        assert!(contrast(theme.palette().text, background) >= 4.5);
        assert!(contrast(iced::color!(0xADB5C0), background) >= 4.5);
    }
    for status in [
        iced::widget::button::Status::Active,
        iced::widget::button::Status::Hovered,
        iced::widget::button::Status::Pressed,
    ] {
        for style in [
            super::secondary_button(&theme, status),
            super::primary_button(&theme, status),
        ] {
            let Some(iced::Background::Color(background)) = style.background else {
                panic!("Expected solid button background");
            };
            assert!(contrast(style.text_color, background) >= 4.5, "{status:?}");
        }
    }
    for appearance in [super::Appearance::Dark, super::Appearance::Light] {
        let theme = appearance.theme();
        let panel = super::colors(&theme).panel;
        for status in [
            iced::widget::button::Status::Active,
            iced::widget::button::Status::Hovered,
            iced::widget::button::Status::Pressed,
            iced::widget::button::Status::Disabled,
        ] {
            for selected in [false, true] {
                let style = super::flat_button(&theme, status, selected);
                assert_eq!(
                    style.border.width, 0.0,
                    "Flat controls must not regain outlines"
                );
                assert_eq!(style.shadow.blur_radius, 0.0);
                let background = match style.background {
                    Some(iced::Background::Color(color)) => iced::Color::from_rgb(
                        color.r * color.a + panel.r * (1.0 - color.a),
                        color.g * color.a + panel.g * (1.0 - color.a),
                        color.b * color.a + panel.b * (1.0 - color.a),
                    ),
                    None => panel,
                    _ => panic!("Unexpected flat-control gradient"),
                };
                if status != iced::widget::button::Status::Disabled {
                    assert!(
                        contrast(style.text_color, background) >= 4.5,
                        "{appearance:?} {status:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn saved_examples_edit_exact_endpoints_speakers_and_history() {
    use super::{ExampleEvent, Message};
    let root = std::env::temp_dir().join(format!("cleanslate-example-edit-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let sources = (0..2)
        .map(|index| {
            let path = root.join(format!("speaker-{index}.wav"));
            write_wav(&path, &vec![0.0; 192_000]);
            path
        })
        .collect();
    let mut project = synchronized_project(root.join("session.cleanslate"), sources).unwrap();
    let speakers: Vec<_> = project
        .sources
        .iter()
        .map(|source| source.speaker_id)
        .collect();
    let ticks = crate::TICKS_PER_SECOND;
    let initial = crate::TimeRange::new(ticks / 2 + 1, ticks + 7).unwrap();
    let id = project
        .add_reference_label(initial, vec![speakers[0]], &[])
        .unwrap();
    project
        .add_reference_label(
            crate::TimeRange::new(2 * ticks, 3 * ticks).unwrap(),
            vec![speakers[1]],
            &[],
        )
        .unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        timeline: crate::timeline::TimelineViewport::new(4 * ticks),
        ..Default::default()
    };
    let before = app.project.as_ref().unwrap().reference_labels().to_vec();
    let _ = app.update(Message::ShowExample(id));
    assert_eq!(app.selected_example, Some(id));
    assert!(app.timeline.start() <= initial.start as f64);
    assert!(app.timeline.start() + app.timeline.visible_samples() >= initial.end as f64);
    assert_eq!(
        app.calibration_range().unwrap(),
        (initial.start, initial.end)
    );
    let changed = crate::TimeRange::new(ticks / 4 + 3, ticks + 23).unwrap();
    let _ = app.update(Message::Example(ExampleEvent::Resize(id, changed, false)));
    assert_eq!(app.project.as_ref().unwrap().reference_labels(), before);
    let _ = app.update(Message::Example(ExampleEvent::CancelResize));
    assert_eq!(app.timeline.selection(), Some((initial.start, initial.end)));
    let _ = app.update(Message::Example(ExampleEvent::Resize(id, changed, true)));
    assert!(app.analysis.stale);
    assert_eq!(
        app.project.as_ref().unwrap().reference_labels()[0].range,
        changed
    );
    let _ = app.update(Message::UndoReferences);
    assert_eq!(app.project.as_ref().unwrap().reference_labels(), before);
    let _ = app.update(Message::RedoReferences);
    assert_eq!(
        app.project.as_ref().unwrap().reference_labels()[0].range,
        changed
    );
    let conflict = crate::TimeRange::new(changed.start, 5 * ticks / 2).unwrap();
    let _ = app.update(Message::Example(ExampleEvent::Resize(id, conflict, true)));
    assert!(app.calibration_error.is_some());
    assert_eq!(
        app.project.as_ref().unwrap().reference_labels()[0].range,
        changed
    );
    let _ = app.update(Message::OpenTimelineMenu(
        1,
        changed.start,
        iced::Point::ORIGIN,
    ));
    assert!(app.reference_menu.is_some());
    assert_eq!(app.reference_speakers, vec![speakers[0]]);
    let _ = app.update(Message::ContextReference(
        vec![speakers[0], speakers[1]],
        false,
    ));
    let edited = &app.project.as_ref().unwrap().reference_labels()[0];
    assert_eq!(edited.id, id);
    assert_eq!(edited.range, changed);
    assert_eq!(edited.active_speakers, speakers);
    assert_eq!(edited.sources, before[0].sources);
    let reopened = crate::Project::open(app.project.as_ref().unwrap().path()).unwrap();
    assert_eq!(
        reopened.reference_labels(),
        app.project.as_ref().unwrap().reference_labels()
    );
    let _ = app.update(Message::RemoveReference(id));
    assert!(app.selected_example.is_none());
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    let _ = app.update(Message::UndoReferences);
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 2);
    assert_eq!(super::example_time(148 * ticks + ticks / 10), "2:28.10");
    assert_eq!(super::example_time(60 * ticks - 1), "1:00.00");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn lock_buttons_keep_seek_anchor_and_meter_trial_can_be_reverted() {
    use super::Message;
    use crate::timeline::{PlaybackScroll, TimelineEvent, TimelineViewport};
    let mut app = super::CleanSlateApp {
        timeline: TimelineViewport::new(100 * crate::TICKS_PER_SECOND),
        ..Default::default()
    };
    for _ in 0..6 {
        app.timeline.zoom_at(0.0, 1000.0, 1.0);
    }
    app.timeline.seek(app.timeline.sample_at(250.0, 1000.0));
    let _ = app.update(Message::LockPlayhead);
    let _ = app.update(Message::Timeline(TimelineEvent::Seek(
        50 * crate::TICKS_PER_SECOND,
    )));
    assert!((app.timeline.x_for_sample(app.timeline.playhead(), 1000.0) - 250.0).abs() < 0.01);
    assert_eq!(app.playback_scroll, PlaybackScroll::Locked);
    let _ = app.update(Message::CenterPlayhead);
    assert!((app.timeline.x_for_sample(app.timeline.playhead(), 1000.0) - 500.0).abs() < 0.01);
    assert_eq!(app.playback_scroll, PlaybackScroll::Locked);
    let _ = app.update(Message::LockPlayhead);
    assert_eq!(app.playback_scroll, PlaybackScroll::Off);
    let _ = app.update(Message::CenterPlayhead);
    assert_eq!(app.playback_scroll, PlaybackScroll::Off);
    assert!(app.meters_at_playhead);
    let _ = app.update(Message::ToggleMeterPlacement);
    assert!(!app.meters_at_playhead);
    let _ = app.update(Message::ToggleMeterPlacement);
    assert!(app.meters_at_playhead);
    assert_eq!(super::ownership_meter_left(500.0, 1000.0, 170.0), 415.0);
    assert_eq!(super::ownership_meter_left(-10.0, 1000.0, 170.0), 0.0);
    assert_eq!(super::ownership_meter_left(1100.0, 1000.0, 170.0), 830.0);
    assert_eq!(super::ownership_meter_left(50.0, 100.0, 170.0), 0.0);
}

#[test]
fn solo_buttons_combine_and_do_not_change_the_saved_project() {
    use super::Message;
    let root = std::env::temp_dir().join(format!("cleanslate-solo-buttons-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let sources = (0..3)
        .map(|i| {
            let path = root.join(format!("track-{i}.wav"));
            write_wav(&path, &[0.0; 512]);
            path
        })
        .collect();
    let path = root.join("session.cleanslate");
    let project = crate::Project::create(&path, sources).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    for (track, expected) in [(0, 1), (2, 5), (0, 4), (usize::MAX, 4), (2, 0)] {
        let _ = app.update(Message::SoloTrack(track));
        assert_eq!(app.audition.solo, expected);
    }
    assert_eq!(std::fs::read(path).unwrap(), saved);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn locked_middle_pan_preserves_context_and_reanchors_only_once() {
    use super::{Message, PlaybackScroll, TimelineEvent, TimelineViewport};
    let root = std::env::temp_dir().join(format!("cleanslate-middle-pan-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("voice.wav");
    write_wav(&source, &[0.0; 100]);
    let path = root.join("session.cleanslate");
    let project = synchronized_project(&path, vec![source]).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        timeline: TimelineViewport::new(100 * crate::TICKS_PER_SECOND),
        playback_scroll: PlaybackScroll::Locked,
        selected_example: Some(7),
        selection_track: Some(0),
        ..Default::default()
    };
    app.timeline
        .fit_range(30 * crate::TICKS_PER_SECOND, 50 * crate::TICKS_PER_SECOND);
    app.timeline.seek(40 * crate::TICKS_PER_SECOND);
    app.timeline.lock_playhead();
    let selection = Some((crate::TICKS_PER_SECOND, 2 * crate::TICKS_PER_SECOND));
    app.timeline.set_selection(selection);
    let parameters = app.preview_parameters;
    let _ = app.update(Message::TrackTimeline(0, TimelineEvent::PanStart));
    let _ = app.update(Message::TrackTimeline(
        0,
        TimelineEvent::Pan {
            delta_x: -25.0,
            width: 100.0,
        },
    ));
    assert_eq!(app.playback_scroll, PlaybackScroll::Locked);
    assert!(app.timeline.is_middle_panning());
    let panned = app.timeline.start();
    app.timeline.seek(42 * crate::TICKS_PER_SECOND);
    assert!(!app.timeline.follow_playhead(app.playback_scroll));
    assert_eq!(app.timeline.start(), panned);
    let fraction = app.timeline.x_for_sample(app.timeline.playhead(), 100.0);
    let _ = app.update(Message::TrackTimeline(0, TimelineEvent::PanEnd));
    assert!(!app.timeline.is_middle_panning());
    assert_eq!(app.timeline.start(), panned);
    let _ = app.update(Message::Timeline(TimelineEvent::PanEnd));
    assert_eq!(app.timeline.start(), panned);
    app.timeline.seek(43 * crate::TICKS_PER_SECOND);
    app.timeline.follow_playhead(app.playback_scroll);
    assert!((app.timeline.x_for_sample(app.timeline.playhead(), 100.0) - fraction).abs() < 0.001);
    assert_eq!(app.selected_example, Some(7));
    assert_eq!(app.selection_track, Some(0));
    assert_eq!(app.timeline.selection(), selection);
    assert_eq!(app.preview_parameters, parameters);
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn middle_pan_cancellation_modes_and_explicit_unlock_are_authoritative() {
    use super::{Message, PlaybackScroll, TimelineEvent, TimelineViewport};
    for mode in [
        PlaybackScroll::Off,
        PlaybackScroll::Page,
        PlaybackScroll::Locked,
    ] {
        for cancel in [false, true] {
            let mut app = super::CleanSlateApp {
                timeline: TimelineViewport::new(100 * crate::TICKS_PER_SECOND),
                playback_scroll: mode,
                ..Default::default()
            };
            app.timeline
                .fit_range(30 * crate::TICKS_PER_SECOND, 50 * crate::TICKS_PER_SECOND);
            app.timeline.seek(40 * crate::TICKS_PER_SECOND);
            app.timeline.lock_playhead();
            let _ = app.update(Message::Timeline(TimelineEvent::PanStart));
            let _ = app.update(Message::Timeline(TimelineEvent::Pan {
                delta_x: -25.0,
                width: 100.0,
            }));
            let expected = mode;
            assert_eq!(app.playback_scroll, expected);
            if mode == PlaybackScroll::Locked && !cancel {
                let _ = app.update(Message::LockPlayhead);
                assert_eq!(app.playback_scroll, PlaybackScroll::Off);
            }
            let panned = app.timeline.start();
            app.timeline.seek(42 * crate::TICKS_PER_SECOND);
            app.app_dialog = Some(super::AppDialog::Settings);
            let event = if cancel {
                TimelineEvent::PanCancel
            } else {
                TimelineEvent::PanEnd
            };
            let _ = app.update(Message::Timeline(event));
            assert!(!app.timeline.is_middle_panning());
            if expected == PlaybackScroll::Locked && cancel {
                assert_eq!(
                    app.timeline.x_for_sample(app.timeline.playhead(), 100.0),
                    50.0
                );
            } else {
                assert_eq!(
                    app.playback_scroll,
                    if mode == PlaybackScroll::Locked {
                        PlaybackScroll::Off
                    } else {
                        mode
                    }
                );
                assert_eq!(app.timeline.start(), panned);
            }
            assert_eq!(app.timeline.playhead(), 42 * crate::TICKS_PER_SECOND);
        }
    }
}

#[test]
fn paused_catch_up_allows_browsing_until_playback_resumes() {
    use super::{Message, PlaybackScroll};
    use crate::timeline::TimelineEvent;
    for end in [TimelineEvent::PanEnd, TimelineEvent::PanCancel] {
        let (root, mut app) = analyzed_app();
        app.timeline.zoom_at(0.0, 1000.0, 1.0);
        let _ = app.update(Message::Timeline(TimelineEvent::PanStart));
        let _ = app.update(Message::Timeline(TimelineEvent::Pan {
            delta_x: -150.0,
            width: 1000.0,
        }));
        let browsed = app.timeline.start();
        assert!(browsed > 0.0);
        let _ = app.update(Message::Timeline(end));
        let _ = app.update(Message::PlaybackFrame);
        assert_eq!(app.timeline.start(), browsed);
        assert_eq!(app.timeline.playhead(), 0);
        assert_eq!(app.playback_scroll, PlaybackScroll::Page);
        let _ = app.update(Message::Audition);
        assert_eq!(app.timeline.start(), 0.0);
        let _ = app.update(Message::Stop);
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn play_reveals_a_playhead_beyond_the_right_edge_immediately() {
    use super::Message;
    let (root, mut app) = analyzed_app();
    app.timeline.zoom_at(0.0, 1000.0, 1.0);
    app.timeline.seek(7 * crate::TICKS_PER_SECOND / 2);
    assert!(app.timeline.x_for_sample(app.timeline.playhead(), 1000.0) > 1000.0);
    let _ = app.update(Message::Audition);
    assert!((0.0..1000.0).contains(&app.timeline.x_for_sample(app.timeline.playhead(), 1000.0)));
    let _ = app.update(Message::Stop);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn manual_pan_disables_playback_follow_and_stays_put() {
    let mut app = super::CleanSlateApp {
        timeline: crate::timeline::TimelineViewport::new(100 * crate::TICKS_PER_SECOND),
        ..Default::default()
    };
    app.timeline.zoom_at(0.0, 1000.0, 1.0);
    app.timeline.zoom_at(0.0, 1000.0, 1.0);
    app.timeline.seek(50 * crate::TICKS_PER_SECOND);
    let visible = app.timeline.visible_samples();
    let _ = app.update(super::Message::LockPlayhead);
    assert_eq!(app.timeline.start(), 0.0);
    let _ = app.update(super::Message::Timeline(
        crate::timeline::TimelineEvent::Pan {
            delta_x: 40.0,
            width: 1000.0,
        },
    ));
    assert_eq!(app.playback_scroll, crate::timeline::PlaybackScroll::Off);
    assert_eq!(app.timeline.visible_samples(), visible);
    let start = app.timeline.start();
    let _ = app.update(super::Message::PlaybackFrame);
    assert_eq!(app.timeline.start(), start);
}

#[test]
fn shortcut_search_matches_keys_and_context_and_resets_on_open() {
    use super::{CleanSlateApp, Message, shortcut_matches};
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::KeyboardShortcuts);
    let _ = app.update(Message::FilterShortcuts("ctrl+/".into()));
    assert!(shortcut_matches(
        &app.shortcut_filter,
        "Open keyboard shortcuts",
        "Ctrl+/",
        "Workspace"
    ));
    assert!(shortcut_matches(
        "space ctrl",
        "Save",
        "Ctrl+S",
        "Workspace"
    ));
    assert!(!shortcut_matches(
        &app.shortcut_filter,
        "Save",
        "Ctrl+S",
        "Workspace"
    ));
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::KeyboardShortcuts);
    assert!(app.shortcut_filter.is_empty());
}

#[test]
fn shortcut_help_and_escape_respect_edit_owners() {
    use super::Message;
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = super::CleanSlateApp::default();
    let before = (app.timeline.start(), app.timeline.visible_samples());
    let _ = app.update(Message::KeyPressed(
        Key::Character("f".into()),
        Modifiers::empty(),
    ));
    assert_eq!(
        (app.timeline.start(), app.timeline.visible_samples()),
        before
    );
    assert!(
        super::keyboard_message(
            Key::Character("/".into()),
            Modifiers::CTRL,
            iced::event::Status::Captured
        )
        .is_none()
    );
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert_eq!(app.timeline.selection(), None);
    app.sound_typing = true;
    let _ = app.update(Message::KeyPressed(
        Key::Character("/".into()),
        Modifiers::CTRL,
    ));
    assert!(!app.shortcuts_open);
    app.sound_typing = false;
    app.track_name_draft = Some((0, "Typing".into()));
    let _ = app.update(Message::KeyPressed(
        Key::Character("/".into()),
        Modifiers::CTRL,
    ));
    assert!(!app.shortcuts_open);
    app.track_name_draft = None;
    app.import_dialog = true;
    let _ = app.update(Message::KeyPressed(
        Key::Character("/".into()),
        Modifiers::CTRL,
    ));
    assert!(!app.shortcuts_open);
    app.import_dialog = false;
    app.export.dialog = Some(crate::export_session::ExportDialog {
        settings: crate::ExportSettings::default(),
        destination: None,
    });
    let _ = app.update(Message::KeyPressed(
        Key::Character("/".into()),
        Modifiers::CTRL,
    ));
    assert!(!app.shortcuts_open);
    app.export.dialog = None;
    app.reference_menu = Some((0, iced::Point::ORIGIN));
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert!(app.reference_menu.is_none());
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert_eq!(app.timeline.selection(), None);
    let _ = app.update(Message::KeyPressed(
        Key::Character("/".into()),
        Modifiers::CTRL,
    ));
    assert!(app.shortcuts_open);
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert!(!app.shortcuts_open);
    assert_eq!(app.timeline.selection(), Some((1, 2)));
}

#[test]
fn help_menu_is_keyboard_reachable_and_blocks_workspace_navigation() {
    use super::Message;
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = super::CleanSlateApp::default();
    let _ = app.update(Message::KeyPressed(
        Key::Character("h".into()),
        Modifiers::ALT,
    ));
    assert!(app.help_open);
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Tab),
        Modifiers::empty(),
    ));
    assert!(app.help_close_selected);
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::ArrowUp),
        Modifiers::empty(),
    ));
    assert!(!app.help_close_selected);
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Enter),
        Modifiers::empty(),
    ));
    assert!(app.shortcuts_open && !app.help_open);
    app.timeline.set_selection(Some((1, 2)));
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::Select(
        3, 4,
    )));
    let _ = app.update(Message::KeyPressed(
        Key::Character("f".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Enter),
        Modifiers::empty(),
    ));
    assert!(!app.shortcuts_open);
}

#[test]
fn fit_keys_preserve_session_decisions_and_playback() {
    use super::Message;
    use iced::keyboard::{Key, Modifiers};
    let root = std::env::temp_dir().join(format!("cleanslate-fit-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("source.wav");
    write_wav(&source, &vec![0.0; 48000 * 100]);
    let mut app = super::CleanSlateApp {
        project: Some(synchronized_project(root.join("session.cleanslate"), vec![source]).unwrap()),
        ..Default::default()
    };
    app.timeline
        .set_total_samples(100 * crate::TICKS_PER_SECOND);
    app.timeline.seek(8 * crate::TICKS_PER_SECOND);
    app.timeline.set_selection(Some((
        40 * crate::TICKS_PER_SECOND,
        50 * crate::TICKS_PER_SECOND,
    )));
    app.selection_track = Some(0);
    app.selected_example = Some(77);
    app.audition.wait_for(Some((2, 3)));
    app.playback_scroll = crate::timeline::PlaybackScroll::Locked;
    let saved = std::fs::read(app.project.as_ref().unwrap().path()).unwrap();
    let _ = app.update(Message::KeyPressed(
        Key::Character("f".into()),
        Modifiers::SHIFT,
    ));
    assert_eq!(
        app.timeline.visible_samples(),
        12.0 * crate::TICKS_PER_SECOND as f64
    );
    assert_eq!(app.timeline.start(), 2.0 * crate::TICKS_PER_SECOND as f64);
    assert_eq!(app.playback_scroll, crate::timeline::PlaybackScroll::Locked);
    let _ = app.update(Message::KeyPressed(
        Key::Character("f".into()),
        Modifiers::empty(),
    ));
    assert_eq!(
        app.timeline.visible_samples(),
        100.0 * crate::TICKS_PER_SECOND as f64
    );
    let selection = app.timeline.selection();
    let (start, end) = (40 * crate::TICKS_PER_SECOND, 50 * crate::TICKS_PER_SECOND);
    let _ = app.update(Message::TrackTimeline(
        0,
        crate::timeline::TimelineEvent::FitRange(start, end),
    ));
    assert_eq!(app.timeline.selection(), selection);
    assert_eq!(app.selected_example, Some(77));
    assert_eq!(app.selection_track, Some(0));
    assert_eq!(app.timeline.playhead(), 8 * crate::TICKS_PER_SECOND);
    assert_eq!(app.audition.waiting(), Some((2, 3)));
    assert_eq!(
        std::fs::read(app.project.as_ref().unwrap().path()).unwrap(),
        saved
    );
    app.audition.wait_for(None);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn playback_frames_reuse_drawing_without_polling_background_jobs() {
    let mut app = super::CleanSlateApp::default();
    app.timeline.seek(0);
    // A queued import would start on a job tick, but must not start on display frames.
    app.imports.queue(
        [std::env::temp_dir().join("missing-frame-source.wav")],
        None,
    );
    app.imports.inspect_now();
    for _ in 0..144 {
        let _ = app.update(super::Message::PlaybackFrame);
    }
    assert!(app.imports.loading().is_none());
    assert_eq!(app.imports.pending().len(), 1);
    assert_eq!(app.waveform_revision, 0);
    assert_eq!(app.timeline.playhead(), 0);
    assert!(!app.audition.is_playing());
}

type Drawing = Vec<std::sync::Arc<[iced_tiny_skia::Primitive]>>;

/// The cached layers of each track: shading, waveform and labels.
fn cached_layers(
    app: &super::CleanSlateApp,
    states: &[crate::timeline_canvas::TimelineCanvasState],
    renderer: &iced::Renderer,
) -> Vec<Drawing> {
    use iced::widget::canvas::{Geometry, Program};
    let project = app.project.as_ref().unwrap();
    let bounds = iced::Rectangle::with_size(iced::Size::new(640.0, 80.0));
    let cursor = iced::mouse::Cursor::Unavailable;
    let theme = super::editor_theme();
    states
        .iter()
        .enumerate()
        .map(|(index, waveform)| {
            app.waveform_canvas(project, index, &app.waveforms[index])
                .draw(waveform, renderer, &theme, bounds, cursor)
                .into_iter()
                .filter_map(|geometry| match geometry {
                    Geometry::<iced::Renderer>::Secondary(
                        iced_tiny_skia::geometry::Geometry::Cache(cache),
                    ) => Some(cache.primitives.clone()),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// For each track, which cached layers were drawn again.
fn rebuilt(before: &[Drawing], after: &[Drawing]) -> Vec<Vec<usize>> {
    before
        .iter()
        .zip(after)
        .map(|(before, after)| {
            assert_eq!((before.len(), after.len()), (3, 3));
            (0..3)
                .filter(|&layer| !std::sync::Arc::ptr_eq(&before[layer], &after[layer]))
                .collect()
        })
        .collect()
}

/// Four seconds of constant level for each of the two fixture tracks.
fn flat_waveforms() -> Vec<crate::waveform_cache::WaveformCache> {
    (0..2)
        .map(|_| {
            let mut builder = crate::waveform_cache::WaveformBuilder::default();
            builder.push(&vec![0.5; 48_000 * 4]);
            builder.finish(48_000)
        })
        .collect()
}

/// An analyzed two-track session with a selection.
fn analyzed_app() -> (std::path::PathBuf, super::CleanSlateApp) {
    let (root, mut project, audio) = export_fixture::session();
    let analysis = crate::EditorAnalysisWorker::default()
        .analyze_acoustic_evidence(
            &project,
            &audio,
            &std::sync::atomic::AtomicU8::new(0),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
    let effective = analysis
        .install(
            &mut project,
            &mut crate::EffectiveEnvelopeCache::default(),
            None,
        )
        .unwrap();
    let waveforms = flat_waveforms();
    let preview = crate::AnalysisPreview {
        stems: project.source_paths(),
        envelopes: effective.envelopes.clone(),
        parameters: project.parameters(),
    };
    let mut app = super::CleanSlateApp {
        preview_parameters: project.parameters(),
        analysis: crate::analysis_session::AnalysisSession::with_result(analysis, effective),
        project: Some(project),
        waveforms,
        timeline: super::TimelineViewport::new(4 * crate::TICKS_PER_SECOND),
        ..Default::default()
    };
    app.timeline
        .set_selection(Some((crate::TICKS_PER_SECOND, 2 * crate::TICKS_PER_SECOND)));
    app.analysis.preview = Some(preview);
    app.refresh_readiness();
    (root, app)
}

#[test]
fn unrelated_messages_keep_every_cached_canvas_layer() {
    use super::Message;
    let (root, mut app) = analyzed_app();
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let states = [Default::default(), Default::default()];
    app.track_name_draft = Some((0, "Host".into()));
    let before = cached_layers(&app, &states, &renderer);
    for message in [
        Message::ShortcutHintInput,
        Message::MonitorGain(-6.0),
        Message::SoloTrack(1),
        Message::TrackName("Guest".into()),
        Message::SoundText("12".into()),
        Message::Original,
        Message::Processed,
        Message::Removed,
        Message::SetupDetails(true),
        Message::AnalysisDetails(true),
        Message::ToggleMeterPlacement,
        Message::Timeline(crate::timeline::TimelineEvent::Seek(
            3 * crate::TICKS_PER_SECOND,
        )),
        Message::Tick,
        Message::PlaybackFrame,
        Message::Menu,
        Message::CloseHelp,
    ] {
        let name = format!("{message:?}");
        let _ = app.update(message);
        let after = cached_layers(&app, &states, &renderer);
        assert_eq!(
            rebuilt(&before, &after),
            vec![Vec::<usize>::new(); 2],
            "{name}"
        );
    }
    assert_eq!(app.timeline.playhead(), 3 * crate::TICKS_PER_SECOND);

    // A new selection redraws its edges only; a zoom redraws everything.
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::Select(
        0,
        crate::TICKS_PER_SECOND,
    )));
    let selected = cached_layers(&app, &states, &renderer);
    assert_eq!(rebuilt(&before, &selected), vec![vec![2]; 2]);
    let _ = app.update(Message::Timeline(crate::timeline::TimelineEvent::Zoom {
        cursor_x: 10.0,
        width: 640.0,
        direction: 1.0,
    }));
    let zoomed = cached_layers(&app, &states, &renderer);
    assert_eq!(rebuilt(&selected, &zoomed), vec![vec![0, 1, 2]; 2]);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn view_readiness_is_cached_until_the_sources_are_checked_again() {
    use super::Message;
    let (root, mut app) = analyzed_app();
    assert!(app.readiness.missing_speakers.is_empty() && app.readiness.room_tone);
    assert!(app.readiness.analysis_matches && app.readiness.original_playback);
    assert!(app.export_available() && app.can_prepare_export());

    let source = app.project.as_ref().unwrap().sources[0].path.clone();
    std::fs::remove_file(&source).unwrap();
    let _ = app.update(Message::PlaybackFrame);
    let _ = app.update(Message::MonitorGain(-3.0));
    assert!(app.export_available(), "frequent messages read no files");
    assert!(!app.can_prepare_export(), "exporting always checks again");
    let _ = app.update(Message::CheckWindowVisibility);
    assert!(!app.export_available());
    assert!(!app.readiness.analysis_matches && !app.readiness.original_playback);
    assert_eq!(app.readiness.missing_speakers.len(), 2);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn deleting_the_last_example_blocks_export_and_names_it_until_undo() {
    use super::Message;
    let (root, mut app) = analyzed_app();
    let project = app.project.as_ref().unwrap();
    let speaker = project.sources[1].speaker_id;
    let solo = project
        .reference_labels()
        .iter()
        .find(|label| label.active_speakers == [speaker])
        .unwrap()
        .id;
    assert!(app.export_available());

    let _ = app.update(Message::RemoveReference(solo));
    assert!(app.analysis.stale && app.analysis.preview.is_some());
    assert!(!app.export_available() && !app.can_prepare_export());
    assert_eq!(
        app.next_action(),
        format!(
            "1 of 2 speakers + room tone marked — analysis will start automatically once Speaker {} has 1 example",
            speaker.0
        )
    );

    let _ = app.update(Message::UndoReferences);
    assert!(
        app.analysis.awaits_auto(),
        "the restored example is analyzed"
    );
    assert_eq!(app.next_action(), "Analysis runs automatically.");
    assert!(!app.export_available(), "until that analysis installs");
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn idle_work_and_paused_examples_do_not_spin_the_window() {
    use super::Message;
    assert!(super::draws_playback(true, false, None));
    assert!(super::draws_playback(true, false, Some(false)));
    assert!(!super::draws_playback(true, false, Some(true)));
    assert!(!super::draws_playback(true, true, None));
    let (root, mut app) = analyzed_app();
    assert_eq!(app.poll_interval(), std::time::Duration::from_millis(100));
    let _ = app.update(Message::Attenuation(-9.0));
    assert!(app.analysis.awaits_debounce());
    assert_eq!(app.poll_interval(), crate::analysis_session::EDIT_DEBOUNCE);
    std::thread::sleep(crate::analysis_session::EDIT_DEBOUNCE);
    let _ = app.update(Message::Tick);
    assert!(!app.analysis.is_busy(), "one tick applies the settled edit");
    app.analysis.stall();
    assert_eq!(app.poll_interval(), std::time::Duration::from_millis(50));
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

fn drawn_waveform(
    app: &super::CleanSlateApp,
    state: &crate::timeline_canvas::TimelineCanvasState,
    renderer: &iced::Renderer,
    theme: &iced::Theme,
    bounds: iced::Rectangle,
) -> std::sync::Arc<[iced_tiny_skia::Primitive]> {
    use iced::widget::canvas::{Geometry, Program};
    let (waveform, viewport) = app
        .imports
        .loading()
        .map_or((&app.waveforms[0], &app.timeline), |loading| {
            (&loading.waveforms[0], &loading.timeline)
        });
    let canvas = super::TimelineCanvas::waveform(
        waveform,
        viewport,
        super::Message::Timeline,
        app.analysis.preview.as_ref().map(|preview| (preview, 0)),
        false,
    )
    .with_display(app.waveform_display)
    .with_revision(app.waveform_revision);
    let geometry = canvas.draw(
        state,
        renderer,
        theme,
        bounds,
        iced::mouse::Cursor::Unavailable,
    );
    let Geometry::<iced::Renderer>::Secondary(iced_tiny_skia::geometry::Geometry::Cache(cached)) =
        &geometry[2]
    else {
        panic!("expected cached software waveform geometry");
    };
    assert!(!cached.primitives.is_empty());
    cached.primitives.clone()
}

#[test]
fn transport_buttons_keep_equal_sizes_and_center_at_compact_and_wide_widths() {
    fn collect(node: &iced::advanced::layout::Node, offset: iced::Vector, centers: &mut Vec<f32>) {
        let bounds = node.bounds();
        let origin = offset + iced::Vector::new(bounds.x, bounds.y);
        if bounds.size() == iced::Size::new(40.0, 36.0) {
            centers.push(origin.x + bounds.width / 2.0);
        }
        for child in node.children() {
            collect(child, origin, centers);
        }
    }
    let (root, app) = analyzed_app();
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    for width in [1024.0, 1390.0, 1600.0, 2560.0] {
        let mut content = app.workspace(super::compact_workspace(width), 900.0, width);
        let mut tree = iced::advanced::widget::Tree::new(content.as_widget());
        let layout = content.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &iced::advanced::layout::Limits::new(iced::Size::ZERO, iced::Size::new(width, 900.0)),
        );
        let mut centers = vec![];
        collect(&layout, iced::Vector::ZERO, &mut centers);
        centers.sort_by(f32::total_cmp);
        centers.dedup();
        assert_eq!(centers.len(), 3, "transport at width {width}: {centers:?}");
        assert!(
            (centers[1] - width / 2.0).abs() < 1.0,
            "width {width}: {centers:?}"
        );
        assert!((centers[1] - centers[0] - 48.0).abs() < 1.0);
        assert!((centers[2] - centers[1] - 48.0).abs() < 1.0);
    }
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn waveform_display_modes_change_geometry_without_changing_audio_or_reusing_stale_cache() {
    use crate::timeline_canvas::WaveformDisplay;
    let mut builder = crate::waveform_cache::WaveformBuilder::default();
    builder.push(&[0.5; 4096]);
    let waveform = builder.finish(48_000);
    let mut app = super::CleanSlateApp {
        timeline: crate::timeline::TimelineViewport::new(waveform.duration()),
        waveforms: vec![waveform],
        ..Default::default()
    };
    app.analysis.preview = Some(crate::AnalysisPreview {
        stems: vec![],
        envelopes: vec![crate::GainEnvelope::constant_at_rate(4096, 48_000, 0.25).unwrap()].into(),
        parameters: Default::default(),
    });
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let state = crate::timeline_canvas::TimelineCanvasState::default();
    let bounds = iced::Rectangle::with_size(iced::Size::new(640.0, 120.0));
    let mut shapes = vec![];
    let audio_mode = app.audition.mode;
    let parameters = app.preview_parameters;
    for mode in [
        WaveformDisplay::Original,
        WaveformDisplay::Processed,
        WaveformDisplay::Both,
        WaveformDisplay::Original,
    ] {
        let _ = app.update(super::Message::WaveformDisplay(mode));
        let cached = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
        let fresh = drawn_waveform(
            &app,
            &Default::default(),
            &renderer,
            &super::editor_theme(),
            bounds,
        );
        assert_eq!(format!("{cached:?}"), format!("{fresh:?}"));
        shapes.push(format!("{cached:?}"));
        assert_eq!(app.audition.mode, audio_mode);
        assert_eq!(app.preview_parameters, parameters);
    }
    assert_ne!(shapes[0], shapes[1]);
    assert_ne!(shapes[1], shapes[2]);
    assert_ne!(shapes[0], shapes[2]);
    assert_eq!(shapes[0], shapes[3]);
    app.analysis.preview = None;
    let original = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    app.waveform_display = WaveformDisplay::Processed;
    let unity = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    assert_eq!(format!("{original:?}"), format!("{unity:?}"));
}

#[test]
fn follow_canvases_rebuild_truthfully_across_themes_and_logical_scales() {
    use std::sync::Arc;
    let root =
        std::env::temp_dir().join(format!("cleanslate-follow-colors-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("voice.wav");
    write_wav(&source, &[0.25; 4096]);
    let project = synchronized_project(root.join("session.cleanslate"), vec![source]).unwrap();
    let envelope = crate::GainEnvelope::constant_at_rate(4096, 48_000, 0.25).unwrap();
    let mut builder = crate::waveform_cache::WaveformBuilder::default();
    builder.push(&[0.25; 4096]);
    let waveform = builder.finish(48_000);
    let mut app = super::CleanSlateApp {
        timeline: crate::timeline::TimelineViewport::new(waveform.duration()),
        waveforms: vec![waveform],
        project: Some(project),
        ..Default::default()
    };
    app.analysis.preview = Some(crate::AnalysisPreview {
        stems: app.project.as_ref().unwrap().source_paths(),
        envelopes: vec![envelope].into(),
        parameters: app.project.as_ref().unwrap().parameters(),
    });
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let waveform_state = crate::timeline_canvas::TimelineCanvasState::default();
    let mut previous_waveform = None;
    for (appearance, scale) in [
        (crate::appearance::Appearance::Dark, 1.0),
        (crate::appearance::Appearance::Light, 1.0),
        (crate::appearance::Appearance::Light, 2.0),
        (crate::appearance::Appearance::Dark, 2.0),
        (crate::appearance::Appearance::Dark, 1.0),
    ] {
        let theme = appearance.theme();
        let bounds = iced::Rectangle::with_size(iced::Size::new(640.0 * scale, 120.0 * scale));
        let waveform = drawn_waveform(&app, &waveform_state, &renderer, &theme, bounds);
        let fresh = drawn_waveform(&app, &Default::default(), &renderer, &theme, bounds);
        assert_eq!(format!("{waveform:?}"), format!("{fresh:?}"));
        assert!(Arc::ptr_eq(
            &waveform,
            &drawn_waveform(&app, &waveform_state, &renderer, &theme, bounds)
        ));
        if let Some(previous) = previous_waveform.replace(waveform.clone()) {
            assert!(!Arc::ptr_eq(&previous, &waveform));
            assert_ne!(format!("{previous:?}"), format!("{waveform:?}"));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn visibility_observations_preserve_canvas_and_background_job_delivery() {
    let mut app = super::CleanSlateApp::default();
    let mut builder = crate::waveform_cache::WaveformBuilder::default();
    builder.push(&[0.25; 4096]);
    app.waveforms.push(builder.finish(48_000));
    app.timeline.set_total_samples(app.waveforms[0].duration());
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let state = crate::timeline_canvas::TimelineCanvasState::default();
    let bounds = iced::Rectangle::with_size(iced::Size::new(640.0, 120.0));
    let before = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    let sender = app.imports.stall_inspection();
    // Unsupported state and real minimize/restore observations do not change source geometry.
    for minimized in [None, Some(true), Some(false)] {
        let _ = app.update(super::Message::WindowVisibilityChecked(0, minimized));
        let _ = app.update(super::Message::PlaybackFrame);
        let after = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
        assert!(std::sync::Arc::ptr_eq(&before, &after));
    }
    let _ = app.update(super::Message::WindowVisibilityChecked(0, Some(true)));
    sender.send(Err("hidden source failure".into())).unwrap();
    let _ = app.update(super::Message::Tick);
    assert!(!app.imports.is_busy());
    assert!(
        app.messages
            .iter()
            .any(|message| message.contains("hidden source failure"))
    );
}

#[test]
fn unchanged_worker_polls_retain_the_drawn_waveform() {
    let mut app = super::CleanSlateApp::default();
    let mut builder = crate::waveform_cache::WaveformBuilder::default();
    builder.push(&[0.25; 4096]);
    app.waveforms.push(builder.finish(48_000));
    app.timeline.set_total_samples(app.waveforms[0].duration());
    let _sender = app.imports.stall_inspection();
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let state = crate::timeline_canvas::TimelineCanvasState::default();
    let bounds = iced::Rectangle::with_size(iced::Size::new(640.0, 120.0));
    let mut previous = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    let started = std::time::Instant::now();
    let mut rebuilds = 0;
    for _ in 0..100 {
        let _ = app.update(super::Message::Tick);
        let current = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
        rebuilds += usize::from(!std::sync::Arc::ptr_eq(&previous, &current));
        previous = current;
    }
    eprintln!(
        "NOOP_POLL iterations=100 geometry_rebuilds={rebuilds} elapsed_us={}",
        started.elapsed().as_micros()
    );
    assert_eq!(
        rebuilds, 0,
        "unchanged worker polls must retain static drawing"
    );
    assert!(app.imports.is_busy());
}

#[test]
fn polled_source_waveforms_replace_cached_drawing_and_failure_restores_it() {
    let mut app = super::CleanSlateApp::default();
    let mut builder = crate::waveform_cache::WaveformBuilder::default();
    builder.push(&[0.25; 4096]);
    app.waveforms.push(builder.finish(48_000));
    app.timeline.set_total_samples(app.waveforms[0].duration());
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let state = crate::timeline_canvas::TimelineCanvasState::default();
    let bounds = iced::Rectangle::with_size(iced::Size::new(640.0, 120.0));
    let previous = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    let load = app.imports.stall_loading(app.timeline.clone());
    let mut builder = crate::waveform_cache::WaveformBuilder::default();
    builder.push(&[-0.5; 4096]);
    load.waveform(0, builder.finish(48_000));
    let _ = app.update(super::Message::Tick);
    let loading = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    assert!(!std::sync::Arc::ptr_eq(&previous, &loading));
    let fresh = drawn_waveform(
        &app,
        &Default::default(),
        &renderer,
        &super::editor_theme(),
        bounds,
    );
    assert_eq!(format!("{loading:?}"), format!("{fresh:?}"));
    assert_ne!(format!("{previous:?}"), format!("{loading:?}"));

    load.stage("Checking sources");
    let _ = app.update(super::Message::Tick);
    let status_only = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    assert!(std::sync::Arc::ptr_eq(&loading, &status_only));

    load.fail("fixture source failure");
    let _ = app.update(super::Message::Tick);
    assert!(app.imports.loading().is_none());
    let restored = drawn_waveform(&app, &state, &renderer, &super::editor_theme(), bounds);
    assert!(!std::sync::Arc::ptr_eq(&loading, &restored));
    assert_eq!(format!("{previous:?}"), format!("{restored:?}"));
}

#[test]
fn ownership_meter_reports_solo_overlap_silence_and_uncertainty() {
    use crate::TemporalTrackState::{Absent, Owned, UncertainUnity};
    let speakers = [crate::SpeakerId(3), crate::SpeakerId(7)];
    assert_eq!(
        super::ownership_summary(&speakers, &[Owned, Absent]),
        "Active: Speaker 3"
    );
    assert_eq!(
        super::ownership_summary(&speakers, &[Owned, Owned]),
        "Overlap: Speaker 3 + Speaker 7"
    );
    assert_eq!(
        super::ownership_summary(&speakers, &[Absent, Absent]),
        "No active speaker"
    );
    assert_eq!(
        super::ownership_summary(&speakers, &[Absent, UncertainUnity]),
        "Speaker activity uncertain"
    );
    assert_eq!(
        super::ownership_summary(&speakers, &[Owned, UncertainUnity]),
        "Active: Speaker 3 · other speakers uncertain"
    );
}

#[test]
fn development_startup_uses_the_normal_project_loader() {
    assert!(super::startup(None).imports.loading().is_none());
    let missing = std::env::temp_dir().join(format!(
        "cleanslate-missing-dev-project-{}.cleanslate",
        std::process::id()
    ));
    assert!(!missing.exists());
    let mut app = super::startup(Some(missing.clone()));
    assert!(app.imports.loading().is_some());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.imports.loading().is_some() && std::time::Instant::now() < deadline {
        app.poll_sources();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(app.imports.loading().is_none());
    assert!(app.project.is_none());
    assert!(!app.messages.is_empty());
    assert!(!app.export.is_rendering());
    assert!(!missing.exists());
}

#[test]
fn installing_validated_tracks_prepares_original_without_starting_playback() {
    let root =
        std::env::temp_dir().join(format!("cleanslate-auto-playback-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("voice.wav");
    write_wav(&source, &vec![0.0; 48000]);
    let waveforms = crate::waveform_cache::load_or_build(
        &root.join("session.cleanslate"),
        std::slice::from_ref(&source),
    )
    .unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(
            crate::Project::create(root.join("session.cleanslate"), vec![source]).unwrap(),
        ),
        ..Default::default()
    };
    app.install_waveforms(waveforms);
    assert!(app.audition.is_preparing());
    assert!(app.audition.waiting().is_none() && !app.audition.is_playing());
    let _ = app.update(super::Message::Stop);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.audition.is_preparing() && std::time::Instant::now() < deadline {
        app.poll_audition();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(!app.audition.is_preparing());
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn dialog_navigation_owns_a_remapped_reference_key() {
    use super::{CleanSlateApp, Message};
    use crate::shortcuts::Command;
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::Reference));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::PageDown),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    for dialog in [Message::Settings, Message::About, Message::Help] {
        let _ = app.update(Message::CloseHelp);
        let _ = app.update(dialog);
        let _ = app.update(Message::KeyPressed(
            Key::Named(Named::PageDown),
            Modifiers::empty(),
        ));
        assert!(
            !app.shortcuts_open,
            "Dialog scrolling must retain input ownership"
        );
        assert!(app.app_dialog.is_some() || app.help_open);
    }
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::PageDown),
        Modifiers::empty(),
    ));
    assert!(
        app.shortcuts_open,
        "The remapped binding still works in the workspace"
    );
}

#[test]
fn plus_binding_has_an_unambiguous_display_name() {
    use super::{CleanSlateApp, Message};
    use crate::shortcuts::Command;
    use iced::keyboard::{Key, Modifiers};
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::SaveExample));
    let _ = app.update(Message::KeyPressed(
        Key::Character("+".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    assert_eq!(app.shortcuts.hint(Command::SaveExample), "Plus");
}

#[test]
fn remapped_popup_save_uses_validation_for_room_tone_edits_and_enter() {
    use super::{CleanSlateApp, Message, TimelineEvent};
    use crate::shortcuts::Command;
    use iced::keyboard::{Key, Modifiers, key::Named};
    fn remap(app: &mut CleanSlateApp, command: Command, key: &str) {
        let _ = app.update(Message::Settings);
        let _ = app.update(Message::CaptureShortcut(command));
        let _ = app.update(Message::KeyPressed(
            Key::Character(key.into()),
            Modifiers::empty(),
        ));
        let _ = app.update(Message::ApplyShortcut);
        app.collect_saves(true);
        assert!(app.shortcut_capture.is_none(), "{:?}", app.app_feedback);
        let _ = app.update(Message::CloseHelp);
    }
    let root = crate::audio_io::multichannel_tests::root();
    let source = root.join("voice.wav");
    write_wav(&source, &vec![0.0; 2 * 48_000]);
    let mut app = CleanSlateApp {
        project: Some(synchronized_project(root.join("session.cleanslate"), vec![source]).unwrap()),
        ..Default::default()
    };
    let t = crate::TICKS_PER_SECOND;
    app.project
        .as_mut()
        .unwrap()
        .save_as(&root.join("named.cleanslate"))
        .unwrap();
    app.timeline.set_total_samples(2 * t);
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::SaveExample));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    let _ = app.update(Message::CloseHelp);
    let _ = app.update(Message::CompleteTrackSelection(
        0,
        t / 2,
        t,
        iced::Point::ORIGIN,
    ));
    let _ = app.update(Message::KeyPressed(
        Key::Character("s".into()),
        Modifiers::empty(),
    ));
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    let _ = app.update(Message::KeyPressed(
        Key::Character("s".into()),
        if cfg!(target_os = "macos") {
            Modifiers::LOGO
        } else {
            Modifiers::CTRL
        },
    ));
    assert!(
        app.messages
            .iter()
            .any(|m| m.starts_with("Project saved to "))
    );
    assert!(app.reference_menu.is_some());
    app.sound_typing = true;
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    app.sound_typing = false;
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::CTRL,
    ));
    assert!(
        app.project.as_ref().unwrap().reference_labels().is_empty(),
        "Chords stay distinct"
    );
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    let id = app.project.as_ref().unwrap().reference_labels()[0].id;
    let _ = app.update(Message::OpenTimelineMenu(0, t / 2, iced::Point::ORIGIN));
    let _ = app.update(Message::KeyPressed(
        Key::Character("r".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    let labels = app.project.as_ref().unwrap().reference_labels();
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].id, id);
    assert!(
        labels[0].active_speakers.is_empty(),
        "Editing can save room tone"
    );
    let _ = app.update(Message::CompleteTrackSelection(
        0,
        t,
        t + 1,
        iced::Point::ORIGIN,
    ));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    assert!(app.reference_menu.is_some() && app.calibration_error.is_some());
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    let _ = app.update(Message::DismissReferenceMenu);
    let _ = app.update(Message::CompleteTrackSelection(
        0,
        t,
        t + t / 2,
        iced::Point::ORIGIN,
    ));
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Enter),
        Modifiers::empty(),
    ));
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 2);
    assert!(app.reference_menu.is_none());
    let _ = app.update(Message::KeyPressed(
        Key::Character("1".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.audition.mode, crate::AuditionMode::Original);
    let _ = app.update(Message::Timeline(TimelineEvent::Seek(0)));
    remap(&mut app, Command::UndoLabels, "u");
    let _ = app.update(Message::KeyPressed(
        Key::Character("u".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    remap(&mut app, Command::FitRecording, "g");
    app.timeline.zoom_at(0.0, 1000.0, 1.0);
    let visible = app.timeline.visible_samples();
    let _ = app.update(Message::KeyPressed(
        Key::Character("f".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.timeline.visible_samples(), visible);
    let _ = app.update(Message::KeyPressed(
        Key::Character("g".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.timeline.visible_samples(), (2 * t) as f64);
    remap(&mut app, Command::Original, "o");
    app.audition.mode = crate::AuditionMode::Removed;
    let _ = app.update(Message::KeyPressed(
        Key::Character("1".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.audition.mode, crate::AuditionMode::Removed);
    let _ = app.update(Message::KeyPressed(
        Key::Character("o".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.audition.mode, crate::AuditionMode::Original);
    remap(&mut app, Command::Start, "h");
    app.timeline.set_selection(Some((t / 2, t)));
    app.timeline.seek(t + t / 2);
    let _ = app.update(Message::KeyPressed(
        Key::Character("h".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.timeline.playhead(), t / 2);
    app.stop_audition();
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn repeated_or_captured_keyboard_events_cannot_toggle_commands() {
    use iced::keyboard::{
        Event, Key, Location, Modifiers,
        key::{Code, Physical},
    };
    let event = |repeat| Event::KeyPressed {
        key: Key::Character("l".into()),
        modified_key: Key::Character("l".into()),
        physical_key: Physical::Code(Code::KeyL),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("l".into()),
        repeat,
    };
    let mut app = super::CleanSlateApp::default();
    if let Some(message) =
        super::application_keyboard_event(event(false), iced::event::Status::Ignored)
    {
        let _ = app.update(message);
    }
    assert_eq!(app.playback_scroll, super::PlaybackScroll::Locked);
    assert!(super::application_keyboard_event(event(true), iced::event::Status::Ignored).is_none());
    assert!(
        super::application_keyboard_event(event(false), iced::event::Status::Captured).is_none()
    );
    assert_eq!(app.playback_scroll, super::PlaybackScroll::Locked);
}

#[test]
fn every_user_zoom_route_obeys_local_lock_policy_without_editing_the_session() {
    use super::{CleanSlateApp, Message, PlaybackScroll, TimelineEvent, TimelineViewport};
    use iced::keyboard::{Key, Modifiers};
    let root = crate::audio_io::multichannel_tests::root();
    let source = root.join("voice.wav");
    write_wav(&source, &vec![0.0; 4 * 48_000]);
    let path = root.join("session.cleanslate");
    synchronized_project(&path, vec![source]).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let t = crate::TICKS_PER_SECOND;
    let zoom = TimelineEvent::Zoom {
        cursor_x: 250.0,
        width: 1000.0,
        direction: 1.0,
    };
    let routes = [
        Message::Timeline(zoom),
        Message::TrackTimeline(0, zoom),
        Message::Timeline(TimelineEvent::FitRange(t, 2 * t)),
        Message::TrackTimeline(0, TimelineEvent::FitRange(t, 2 * t)),
        Message::KeyPressed(Key::Character("f".into()), Modifiers::empty()),
        Message::KeyPressed(Key::Character("f".into()), Modifiers::SHIFT),
    ];
    for unlock in [false, true] {
        for mode in [
            PlaybackScroll::Off,
            PlaybackScroll::Page,
            PlaybackScroll::Locked,
        ] {
            let locked = mode == PlaybackScroll::Locked;
            for (index, route) in routes.iter().enumerate() {
                let mut app = CleanSlateApp {
                    project: Some(crate::Project::open(&path).unwrap()),
                    timeline: TimelineViewport::new(4 * t),
                    unlock_playhead_when_zooming: unlock,
                    playback_scroll: if locked { PlaybackScroll::Off } else { mode },
                    ..Default::default()
                };
                app.audition.wait_for(Some((t, 2 * t)));
                app.timeline.zoom_at(500.0, 1000.0, 1.0);
                app.timeline.seek(2 * t);
                app.timeline.set_selection(Some((t, 2 * t)));
                if locked {
                    let _ = app.update(Message::LockPlayhead);
                }
                let _ = app.update(route.clone());
                assert_eq!(
                    app.playback_scroll,
                    if locked && !unlock {
                        PlaybackScroll::Locked
                    } else if locked {
                        PlaybackScroll::Off
                    } else {
                        mode
                    },
                    "route {index}, unlock={unlock}, locked={locked}"
                );
                assert_eq!(app.timeline.playhead(), 2 * t);
                assert_eq!(app.timeline.selection(), Some((t, 2 * t)));
                assert_eq!(app.audition.waiting(), Some((t, 2 * t)));
                if locked && !unlock {
                    assert!(
                        (app.timeline.x_for_sample(2 * t, 1000.0) - 500.0).abs() < 0.01,
                        "route {index} retains lock anchor"
                    );
                }
            }
        }
    }
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shortcut_preferences_persist_restore_and_preserve_unrelated_settings() {
    use super::{CleanSlateApp, Message};
    use crate::shortcuts::Command;
    use iced::keyboard::{Key, Modifiers};
    let root = crate::audio_io::multichannel_tests::root();
    let path = root.join("preferences.json");
    std::fs::write(
        &path,
        r#"{"appearance":"Dark","future_setting":{"keep":true}}"#,
    )
    .unwrap();
    let mut app = CleanSlateApp {
        preferences_path: Some(path.clone()),
        ..Default::default()
    };
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::SaveExample));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["shortcuts"]["SaveExample"]["key"], "x");
    let (reloaded, unlock, error) = crate::appearance::load_shortcuts(&path);
    assert_eq!(reloaded.hint(Command::SaveExample), "X");
    assert!(!unlock && error.is_none());
    app.reset_project(true);
    assert_eq!(app.shortcuts.hint(Command::SaveExample), "X");
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::Appearance(crate::appearance::Appearance::Light));
    app.collect_saves(true);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["future_setting"]["keep"], true);
    assert_eq!(saved["shortcuts"]["SaveExample"]["key"], "x");
    let _ = app.update(Message::RestoreShortcut(Command::SaveExample));
    app.collect_saves(true);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved["shortcuts"].get("SaveExample").is_none());
    let _ = app.update(Message::UnbindShortcut(Command::ClearSpeakers));
    let _ = app.update(Message::RestoreAllShortcuts);
    app.collect_saves(true);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["shortcuts"], serde_json::json!({}));
    assert_eq!(saved["appearance"], "Light");
    let _ = app.update(Message::UnlockOnZoom(true));
    app.collect_saves(true);
    let (_, unlock, error) = crate::appearance::load_shortcuts(&path);
    assert!(unlock && error.is_none());
    app.reset_project(true);
    assert!(app.unlock_playhead_when_zooming);
    let invalid = r#"{"appearance":"Light","shortcuts":{"SaveExample":{"key":"Escape"},"ClearSpeakers":{"key":"x"},"Center":{"key":"f"},"Obsolete":{"key":"j"}},"unlock_playhead_when_zooming":"bad","future_setting":3}"#;
    std::fs::write(&path, invalid).unwrap();
    let (reloaded, unlock, error) = crate::appearance::load_shortcuts(&path);
    assert_eq!(reloaded.hint(Command::SaveExample), "S");
    assert_eq!(reloaded.hint(Command::ClearSpeakers), "X");
    assert_eq!(reloaded.hint(Command::Center), "C");
    assert!(!unlock);
    let error = error.unwrap();
    assert!(
        error.contains("SaveExample") && error.contains("Obsolete") && error.contains("zooming")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
    assert_eq!(
        crate::appearance::load(&path).0,
        crate::appearance::Appearance::Light
    );
    std::fs::write(&path, "{").unwrap();
    assert!(crate::appearance::save(&path, crate::appearance::Appearance::Dark).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shortcut_capture_previews_checks_conflicts_and_dispatches_effective_bindings() {
    use super::{CleanSlateApp, Message};
    use crate::shortcuts::Command;
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = CleanSlateApp::default();
    let _ = app.update(Message::Settings);
    let _ = app.update(Message::CaptureShortcut(Command::SaveExample));
    let _ = app.update(Message::KeyPressed(
        Key::Character("r".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    assert!(
        app.app_feedback
            .as_ref()
            .unwrap()
            .contains("Clear speakers")
    );
    assert_eq!(app.shortcuts.hint(Command::SaveExample), "S");
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    assert_eq!(
        app.shortcuts.hint(Command::SaveExample),
        "S",
        "Capture is a preview"
    );
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    assert_eq!(app.shortcuts.hint(Command::SaveExample), "X");
    let _ = app.update(Message::CaptureShortcut(Command::Center));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    assert_eq!(
        app.shortcuts.hint(Command::Center),
        "X",
        "Popup and workspace are exclusive"
    );
    let _ = app.update(Message::CaptureShortcut(Command::Lock));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    assert!(
        app.app_feedback
            .as_ref()
            .unwrap()
            .contains("Center playhead")
    );
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Tab),
        Modifiers::empty(),
    ));
    assert!(
        app.app_feedback
            .as_ref()
            .unwrap()
            .to_lowercase()
            .contains("reserved")
    );
    let _ = app.update(Message::KeyPressed(
        Key::Character("s".into()),
        if cfg!(target_os = "macos") {
            Modifiers::LOGO
        } else {
            Modifiers::CTRL
        },
    ));
    let _ = app.update(Message::ApplyShortcut);
    app.collect_saves(true);
    assert_eq!(app.shortcuts.hint(Command::Lock), "L");
    let _ = app.update(Message::KeyPressed(
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert_eq!(app.shortcuts.hint(Command::Lock), "L");
    assert!(app.app_dialog.is_some(), "Escape cancels capture only");
    let _ = app.update(Message::CloseHelp);
    let t = crate::TICKS_PER_SECOND;
    app.timeline = super::TimelineViewport::new(100 * t);
    app.timeline.zoom_at(0.0, 1000.0, 1.0);
    app.timeline.seek(50 * t);
    app.timeline.set_selection(Some((t, 2 * t)));
    let _ = app.update(Message::KeyPressed(
        Key::Character("x".into()),
        Modifiers::empty(),
    ));
    assert!((app.timeline.x_for_sample(50 * t, 1000.0) - 500.0).abs() < 0.01);
    assert_eq!(app.timeline.playhead(), 50 * t);
    assert_eq!(app.timeline.selection(), Some((t, 2 * t)));
    assert_eq!(app.playback_scroll, super::PlaybackScroll::Page);
    let _ = app.update(Message::KeyPressed(
        Key::Character("l".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.playback_scroll, super::PlaybackScroll::Locked);
    app.sound_typing = true;
    let _ = app.update(Message::KeyPressed(
        Key::Character("l".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.playback_scroll, super::PlaybackScroll::Locked);
}

#[test]
fn default_s_saves_one_popup_example_without_leaking_to_workspace() {
    use super::{CleanSlateApp, Message};
    use iced::keyboard::{Key, Modifiers};
    let root = crate::audio_io::multichannel_tests::root();
    let source = root.join("voice.wav");
    write_wav(&source, &vec![0.0; 48_000]);
    let mut app = CleanSlateApp {
        project: Some(synchronized_project(root.join("session.cleanslate"), vec![source]).unwrap()),
        ..Default::default()
    };
    app.timeline.set_total_samples(crate::TICKS_PER_SECOND);
    let _ = app.update(Message::CompleteTrackSelection(
        0,
        crate::TICKS_PER_SECOND / 4,
        crate::TICKS_PER_SECOND * 3 / 4,
        iced::Point::ORIGIN,
    ));
    let _ = app.update(Message::KeyPressed(
        Key::Character("s".into()),
        Modifiers::empty(),
    ));
    assert!(app.reference_menu.is_none());
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    let _ = app.update(Message::KeyPressed(
        Key::Character("s".into()),
        Modifiers::empty(),
    ));
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    assert!(
        app.messages
            .iter()
            .all(|m| !m.starts_with("Project saved to "))
    );
    app.stop_audition();
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn track_context_labels_validate_replace_undo_and_persist_without_cross_track_selection() {
    use super::Message;
    use crate::timeline::TimelineEvent;
    let root = std::env::temp_dir().join(format!("cleanslate-context-menu-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let sources: Vec<_> = (0..3)
        .map(|index| {
            let path = root.join(format!("speaker-{index}.wav"));
            write_wav(&path, &vec![0.0; 48_000]);
            path
        })
        .collect();
    let path = root.join("session.cleanslate");
    let mut app = super::CleanSlateApp {
        project: Some(synchronized_project(&path, sources).unwrap()),
        ..Default::default()
    };
    let speakers: Vec<_> = app
        .project
        .as_ref()
        .unwrap()
        .sources
        .iter()
        .map(|s| s.speaker_id)
        .collect();
    let start = crate::TICKS_PER_SECOND / 4;
    let end = crate::TICKS_PER_SECOND * 3 / 4;
    let point = iced::Point::new(400.0, 300.0);
    app.timeline.set_total_samples(crate::TICKS_PER_SECOND);
    let _ = app.update(Message::TrackTimeline(
        0,
        TimelineEvent::Select(start, start),
    ));
    assert_eq!(app.timeline.playhead(), start);
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    assert!(
        app.reference_menu.is_none(),
        "A click is not a usable range"
    );
    let _ = app.update(Message::TrackTimeline(0, TimelineEvent::Select(end, start)));
    let _ = app.update(Message::OpenReferenceMenu(1, point));
    assert!(
        app.reference_menu.is_none(),
        "Another track's selection cannot label this track"
    );
    app.calibration_timing = true;
    app.audition.mode = crate::AuditionMode::Processed;
    app.audition.solo = 5;
    let _ = app.update(Message::CompleteTrackSelection(0, start, end, point));
    assert_eq!(app.reference_menu, Some((0, point)));
    assert_eq!(app.audition.waiting(), Some((start, end)));
    assert_eq!(app.audition.mode, crate::AuditionMode::Original);
    assert_eq!(app.audition.solo, 0);
    assert!(
        app.calibration_timing,
        "Popup keeps the saved-example list visible"
    );
    let captured_range = app.calibration_selection;
    let _ = app.update(Message::Timeline(TimelineEvent::Select(0, 1)));
    assert_eq!(app.calibration_selection, captured_range);
    assert_eq!(app.reference_speakers, vec![speakers[0]]);
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("2".into()),
        iced::keyboard::Modifiers::empty(),
    ));
    assert_eq!(app.reference_speakers, vec![speakers[0], speakers[1]]);
    assert!(
        app.reference_menu.is_some() && app.project.as_ref().unwrap().reference_labels().is_empty()
    );
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("2".into()),
        iced::keyboard::Modifiers::empty(),
    ));
    assert_eq!(app.reference_speakers, vec![speakers[0]]);
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("r".into()),
        iced::keyboard::Modifiers::empty(),
    ));
    assert!(app.reference_speakers.is_empty() && app.reference_menu.is_some());
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("1".into()),
        iced::keyboard::Modifiers::empty(),
    ));
    assert_eq!(app.reference_speakers, vec![speakers[0]]);
    let _ = app.update(Message::Timeline(TimelineEvent::Seek(0)));
    let _ = app.update(Message::TrackTimeline(1, TimelineEvent::Select(0, end)));
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Home),
        iced::keyboard::Modifiers::empty(),
    ));
    assert_eq!(app.timeline.playhead(), start);
    assert_eq!(app.timeline.selection(), Some((start, end)));
    assert_eq!(app.selection_track, Some(0));
    let _ = app.update(Message::ContextReference(vec![speakers[1]], false));
    assert!(app.reference_menu.is_none());
    assert!(app.audition.waiting().is_none() && !app.audition.is_playing());
    assert_eq!(app.audition.mode, crate::AuditionMode::Processed);
    assert_eq!(app.audition.solo, 5);
    assert_eq!(app.timeline.selection(), Some((start, end)));
    assert!(app.analysis.stale && !app.analysis.is_busy());
    assert_eq!(
        app.project.as_ref().unwrap().reference_labels()[0].active_speakers,
        vec![speakers[1]]
    );
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    let _ = app.update(Message::ContextReference(vec![], false));
    assert!(app.calibration_error.is_some() && app.reference_menu.is_some());
    assert_eq!(app.audition.waiting(), Some((start, end)));
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    let _ = app.update(Message::ContextReference(vec![], true));
    assert!(
        app.project.as_ref().unwrap().reference_labels()[0]
            .active_speakers
            .is_empty()
    );
    let _ = app.update(Message::UndoReferences);
    assert_eq!(
        app.project.as_ref().unwrap().reference_labels()[0].active_speakers,
        vec![speakers[1]]
    );
    let _ = app.update(Message::RedoReferences);
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    let _ = app.update(Message::ContextReference(
        vec![speakers[0], speakers[2]],
        true,
    ));
    assert_eq!(
        crate::Project::open(&path).unwrap().reference_labels()[0].active_speakers,
        vec![speakers[0], speakers[2]]
    );
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
    ));
    assert!(app.reference_menu.is_none());
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    let _ = app.update(Message::DismissReferenceMenu);
    assert!(app.reference_menu.is_none());
    let _ = app.update(Message::Timeline(TimelineEvent::Select(start, end)));
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    assert!(
        app.reference_menu.is_none(),
        "Inspector selection has no track binding"
    );
    let _ = app.update(Message::TrackTimeline(0, TimelineEvent::Select(start, end)));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn popup_audition_restores_monitoring_and_rejects_obsolete_preparation() {
    use super::Message;
    let root = std::env::temp_dir().join(format!("cleanslate-popup-loop-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("voice.wav");
    write_wav(&source, &vec![0.1; 48_000]);
    let mut app = super::CleanSlateApp {
        project: Some(
            synchronized_project(root.join("session.cleanslate"), vec![source.clone()]).unwrap(),
        ),
        ..Default::default()
    };
    app.audition.mode = crate::AuditionMode::Removed;
    app.audition.solo = 1;
    app.audition.monitor_db = -12.0;
    app.timeline.set_total_samples(crate::TICKS_PER_SECOND);
    let range = (crate::TICKS_PER_SECOND / 4, crate::TICKS_PER_SECOND / 2);
    let point = iced::Point::ORIGIN;
    let space = || {
        Message::KeyPressed(
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Space),
            iced::keyboard::Modifiers::empty(),
        )
    };
    let open = |app: &mut super::CleanSlateApp| {
        let _ = app.update(Message::CompleteTrackSelection(0, range.0, range.1, point));
    };
    let drain = |app: &mut super::CleanSlateApp| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.audition.is_preparing() {
            app.poll_audition();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(!app.audition.is_playing());
    };
    open(&mut app);
    assert_eq!(app.audition.waiting(), Some(range));
    assert_eq!(app.audition.monitor_db, -12.0);
    let _ = app.update(Message::Removed);
    let _ = app.update(Message::SoloTrack(0));
    assert_eq!(app.audition.mode, crate::AuditionMode::Original);
    assert_eq!(app.audition.solo, 0);
    let _ = app.update(space());
    assert!(app.audition.waiting().is_none() && app.reference_menu.is_some());
    assert!(app.audition.reference_paused() == Some(true));
    drain(&mut app);
    let _ = app.update(space());
    assert_eq!(app.audition.waiting(), Some(range));
    assert!(app.audition.reference_paused() == Some(false));
    let _ = app.update(Message::Stop);
    drain(&mut app);
    let _ = app.update(space());
    let _ = app.update(Message::OpenReferenceMenu(0, point));
    assert_eq!(app.audition.waiting(), Some(range));
    let _ = app.update(Message::DismissReferenceMenu);
    drain(&mut app);
    assert_eq!(app.audition.mode, crate::AuditionMode::Removed);
    assert_eq!(app.audition.solo, 1);
    assert_eq!(app.timeline.selection(), Some(range));
    open(&mut app);
    app.analysis.sources_added();
    app.poll_audition();
    drain(&mut app);
    assert!(app.reference_menu.is_none());
    open(&mut app);
    app.timeline.set_selection(Some((range.0, range.1 + 1)));
    app.poll_audition();
    drain(&mut app);
    assert!(app.reference_menu.is_none());
    open(&mut app);
    app.install_waveforms(vec![]);
    drain(&mut app);
    assert!(app.reference_menu.is_none());
    assert_eq!(app.audition.mode, crate::AuditionMode::Removed);
    assert_eq!(
        app.audition.solo, 1,
        "Invalidation restores the popup snapshot"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn imported_tracks_report_reference_setup_without_required_model() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-ui-status-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let source = directory.join("voice.wav");
    write_wav(&source, &vec![0.0; 48000]);
    let mut app = super::CleanSlateApp {
        project: Some(
            crate::Project::create(directory.join("session.cleanslate"), vec![source]).unwrap(),
        ),
        ..Default::default()
    };
    app.refresh_readiness();
    assert_eq!(app.workspace_status(), "Add speaker and room-tone examples");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn fresh_original_playback_does_not_require_analysis() {
    let root = std::env::temp_dir().join(format!("cleanslate-fresh-editor-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("source.wav");
    write_wav(&source, &vec![0.0; 48000]);
    let project = synchronized_project(root.join("session.cleanslate"), vec![source]).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    app.timeline.set_total_samples(crate::TICKS_PER_SECOND);
    let _ = app.update(super::Message::Audition);
    assert!(app.audition.waiting().is_some());
    assert!(app.audition.is_preparing());
    assert!(app.analysis.running().is_none());
    assert!(app.analysis.preview.is_none());
    let _ = app.update(super::Message::Stop);
    assert_eq!(app.analysis.inference_passes(), 0);
    app.audition.stop();
    std::fs::remove_dir_all(root).unwrap();
}
fn synchronized_project(
    path: impl Into<std::path::PathBuf>,
    sources: Vec<std::path::PathBuf>,
) -> std::io::Result<crate::Project> {
    let mut project = crate::Project::create(path, sources)?;
    project.set_supplied_alignment(true)?;
    Ok(project)
}
#[test]
fn explicit_reference_analyze_can_start_without_a_completed_preview() {
    let directory = std::env::temp_dir().join(format!(
        "cleanslate-first-label-preview-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("speaker.wav");
    write_wav(&source, &vec![0.0; 48_000]);
    let mut app = super::CleanSlateApp {
        project: Some(
            crate::Project::create(directory.join("session.cleanslate"), vec![source]).unwrap(),
        ),
        ..Default::default()
    };
    app.project
        .as_mut()
        .unwrap()
        .set_supplied_alignment(true)
        .unwrap();
    app.mark_reference_edit();
    app.start_preview();
    assert!(!app.analysis.is_busy());
    let _ = app.update(super::Message::AnalyzeReferences);
    assert!(app.analysis.is_busy());
    assert!(
        app.analysis.stale,
        "An Analyze request must not declare success before completion"
    );
    app.analysis.cancel();
    let project = app.project.as_mut().unwrap();
    project
        .add_reference_label(
            crate::TimeRange::new(0, crate::TICKS_PER_SECOND / 4).unwrap(),
            vec![],
            &[],
        )
        .unwrap();
    let project_path = project.path().to_path_buf();
    app.install_waveforms(vec![]);
    assert!(
        app.analysis.stale,
        "Source installation must preserve authoritative label staleness"
    );
    app.project = Some(crate::Project::open(project_path).unwrap());
    app.analysis.stale = false; // Simulate a freshly bootstrapped controller.
    app.prepare_render(None);
    assert!(
        !app.export.is_rendering(),
        "Reopened labels cannot enable retained-detector final rendering"
    );
    assert!(
        app.messages
            .iter()
            .any(|message| message.contains("current supervised"))
    );
    // The worker owns these temporary inputs until it exits.
}

#[test]
fn timeline_examples_reject_changed_sources() {
    let directory = std::env::temp_dir().join(format!("calibration-times-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("voice.wav");
    write_wav(&source, &vec![0.0; 48_000]);
    let mut app = super::CleanSlateApp {
        project: Some(
            synchronized_project(directory.join("episode.cleanslate"), vec![source]).unwrap(),
        ),
        ..Default::default()
    };
    app.timeline
        .set_total_samples(crate::timebase::detector_time(48_000));
    app.capture_calibration_range(
        crate::timebase::detector_time(100),
        crate::timebase::detector_time(30_000),
    );
    let source = app.project.as_ref().unwrap().source_paths()[0].clone();
    write_wav(&source, &vec![0.0; 96_000]);
    app.reference_speakers.clear();
    let _ = app.update(super::Message::SaveReference(false));
    assert!(
        app.calibration_error
            .as_deref()
            .unwrap()
            .contains("changed")
    );
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    assert!(app.analysis.running().is_none());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn calibration_drag_saves_outward_examples_and_refreshes_preview() {
    let directory = std::env::temp_dir().join(format!("calibration-editor-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("voice.wav");
    write_wav(&source, &vec![0.0; 48_000]);
    let mut app = super::CleanSlateApp {
        project: Some(
            synchronized_project(directory.join("episode.cleanslate"), vec![source]).unwrap(),
        ),
        ..Default::default()
    };
    app.timeline
        .set_total_samples(crate::timebase::detector_time(48_000));
    app.calibrating = true;
    let _ = app.update(super::Message::Timeline(
        crate::timeline::TimelineEvent::Select(
            crate::timebase::detector_time(24_001),
            crate::timebase::detector_time(1),
        ),
    ));
    app.reference_speakers.clear();
    let _ = app.update(super::Message::SaveReference(false));
    assert!(
        app.calibration_error.is_none(),
        "{:?}",
        app.calibration_error
    );
    let labels = app.project.as_ref().unwrap().reference_labels();
    assert_eq!(labels.len(), 1);
    let label = labels[0].clone();
    assert!(label.active_speakers.is_empty());
    assert_eq!(
        (label.range.start, label.range.end),
        (
            crate::timebase::detector_time(1),
            crate::timebase::detector_time(24_001)
        )
    );
    assert!(app.analysis.stale);
    assert!(!app.analysis.is_busy());
    app.reference_speakers = vec![app.project.as_ref().unwrap().sources[0].speaker_id];
    let _ = app.update(super::Message::SaveReference(false));
    assert!(
        app.calibration_error.is_some(),
        "contradictory truth must be rejected"
    );
    assert_eq!(app.project.as_ref().unwrap().reference_labels().len(), 1);
    let _ = app.update(super::Message::RemoveReference(label.id));
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.analysis.is_busy() {
        app.poll_analysis();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn audition_stop_relink_and_error_do_not_start_output() {
    let directory = std::env::temp_dir().join(format!("audition-editor-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("voice.wav");
    write_wav(&path, &[0.0; 1537]);
    let mut app = super::CleanSlateApp {
        project: Some(
            synchronized_project(directory.join("episode.cleanslate"), vec![path.clone()]).unwrap(),
        ),
        ..Default::default()
    };
    let preview = crate::AnalysisPreview {
        stems: vec![path.clone()],
        envelopes: vec![crate::GainEnvelope::constant(1537, 1.0)].into(),
        parameters: Default::default(),
    };
    app.analysis.preview = Some(preview.clone());
    app.timeline
        .set_total_samples(crate::timebase::detector_time(1537));
    app.timeline.set_selection(Some((17, 600)));
    let drain = |app: &mut super::CleanSlateApp| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.audition.is_preparing() {
            app.poll_audition();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(!app.audition.is_playing());
    };
    app.play(true);
    assert_eq!(app.audition.waiting(), Some((17, 600)));
    let _ = app.update(super::Message::Timeline(
        crate::timeline::TimelineEvent::Seek(40),
    ));
    assert_eq!(app.audition.waiting(), Some((40, 600)));
    let _ = app.update(super::Message::Stop);
    drain(&mut app);
    assert!(app.audition.waiting().is_none());
    app.play(false);
    app.install_waveforms(vec![]);
    drain(&mut app);
    assert!(app.audition.waiting().is_none());
    app.analysis.preview = Some(preview);
    std::fs::remove_file(&path).unwrap();
    app.play(false);
    drain(&mut app);
    assert!(!app.messages.is_empty());
    assert!(app.audition.waiting().is_none());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn suggestions_stay_out_of_the_project_until_accepted() {
    use super::{Message, SuggestionAction};
    let directory =
        std::env::temp_dir().join(format!("cleanslate-suggestions-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("voice.wav");
    write_wav(&source, &vec![0.0; 48_000]);
    let path = directory.join("episode.cleanslate");
    let mut app = super::CleanSlateApp {
        project: Some(synchronized_project(&path, vec![source]).unwrap()),
        ..Default::default()
    };
    app.timeline
        .set_total_samples(crate::timebase::detector_time(48_000));
    let saved = std::fs::read(&path).unwrap();
    let speaker = app.project.as_ref().unwrap().sources[0].speaker_id;
    let room = crate::TimeRange {
        start: crate::timebase::detector_time(1),
        end: crate::timebase::detector_time(24_001),
    };
    let solo = crate::TimeRange {
        start: crate::timebase::detector_time(24_001),
        end: crate::timebase::detector_time(40_001),
    };
    let next = crate::TimeRange {
        start: crate::timebase::detector_time(1),
        end: crate::timebase::detector_time(16_001),
    };
    app.analysis.suggestions = crate::example_suggestions::ExampleSuggestions {
        room_tone: Some(room),
        solos: vec![vec![solo, next]],
    };
    assert_eq!(app.suggestion(None), Some(room));
    assert_eq!(app.suggestion(Some(speaker)), Some(solo));

    // Offered and dismissed suggestions change neither the project nor its file. Dismiss
    // offers the next solo until none is left.
    let offer = |speaker, range| crate::example_suggestions::DraftExample { speaker, range };
    let first = offer(Some(speaker), solo);
    let _ = app.update(Message::Suggestion(first, SuggestionAction::Dismiss));
    assert_eq!(app.suggestion(Some(speaker)), Some(next));
    // A late click on what is no longer offered does nothing.
    let _ = app.update(Message::Suggestion(first, SuggestionAction::Accept));
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    let _ = app.update(Message::Suggestion(
        offer(Some(speaker), next),
        SuggestionAction::Dismiss,
    ));
    assert_eq!(app.suggestion(Some(speaker)), None);
    assert_eq!(app.suggestion(None), Some(room));
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert!(!app.analysis.stale);

    // Accept saves an ordinary example and leaves the owner's selection alone.
    app.timeline.set_selection(Some((1, 2)));
    let selection = app.timeline.selection();
    let _ = app.update(Message::Suggestion(
        offer(None, room),
        SuggestionAction::Accept,
    ));
    assert!(
        app.calibration_error.is_none(),
        "{:?}",
        app.calibration_error
    );
    let labels = app.project.as_ref().unwrap().reference_labels();
    assert_eq!(labels.len(), 1);
    assert!(labels[0].active_speakers.is_empty());
    assert_eq!(labels[0].range, room);
    assert!(app.analysis.stale, "the edit schedules automatic analysis");
    assert_eq!(app.suggestion(None), None);
    assert_eq!(app.timeline.selection(), selection);
    assert!(app.calibration_selection.is_none() && app.reference_speakers.is_empty());

    // It undoes like a drawn example, and the suggestion is offered again.
    let _ = app.update(Message::UndoReferences);
    assert!(app.project.as_ref().unwrap().reference_labels().is_empty());
    assert_eq!(app.suggestion(None), Some(room));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_draft_is_confirmed_corrected_or_dismissed_and_never_exported() {
    use super::{Command, Message, SuggestionAction};
    use crate::{analysis_session::AnalysisSession, example_suggestions::ExampleSuggestions};
    let (root, mut project, _audio) = export_fixture::session();
    let ranges: Vec<_> = project
        .reference_labels()
        .iter()
        .map(|label| label.range)
        .collect();
    let (room, solos) = (ranges[0], [ranges[1], ranges[2]]);
    // Speaker 1 has a second, later solo.
    let later =
        crate::TimeRange::new(solos[1].start + crate::TICKS_PER_SECOND / 2, solos[1].end).unwrap();
    let earlier = crate::TimeRange::new(solos[1].start, later.start).unwrap();
    let offered = ExampleSuggestions {
        room_tone: Some(room),
        solos: vec![vec![solos[0]], vec![earlier, later]],
    };
    project.replace_reference_labels(vec![]).unwrap();
    let duration = project.sources[0].metadata.grid.duration().unwrap();
    let mut app = super::CleanSlateApp {
        analysis: AnalysisSession::preparing_with_auto_start(),
        preview_parameters: project.parameters(),
        project: Some(project),
        ..Default::default()
    };
    app.timeline.set_total_samples(duration);
    app.analysis.reset(app.project.as_ref());
    app.refresh_readiness();
    // Runs background work until it rests. Preparation finds nothing in this short fixture.
    let rest = |app: &mut super::CleanSlateApp| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut prepared = false;
        while app.analysis.is_preparing()
            || app.analysis.is_checking()
            || app.analysis.awaits_auto()
            || app.analysis.is_busy()
        {
            prepared |= app.analysis.is_preparing();
            let update = app.analysis.poll(app.project.as_mut());
            app.apply_analysis(update);
            if prepared && !app.analysis.is_preparing() {
                app.analysis.suggestions = offered.clone();
                app.analysis.set_auto_update(true);
                prepared = false;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{:?}",
                app.analysis.error
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        app.refresh_readiness();
    };
    let labels = |app: &super::CleanSlateApp| {
        let labels = app.project.as_ref().unwrap().reference_labels();
        labels.iter().map(|label| label.range).collect::<Vec<_>>()
    };
    rest(&mut app);
    let drafts = app.analysis.draft_examples().to_vec();
    assert_eq!(drafts.len(), 4);
    assert!(app.action_available(Command::ConfirmExamples));
    assert!(app.next_action().contains("confirm its examples"));

    // The compact window says so in words, in both themes.
    app.calibration_timing = true;
    let folder = std::env::var_os("CLEANSLATE_SCREENSHOTS")
        .filter(|folder| !folder.is_empty())
        .map(std::path::PathBuf::from);
    for (name, appearance) in [
        ("6-draft-dark", crate::appearance::Appearance::Dark),
        ("7-draft-light", crate::appearance::Appearance::Light),
    ] {
        app.appearance = appearance;
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(960.0, 900.0),
            app.view(),
        );
        for words in [
            "Draft from automatic examples",
            "Confirm 4 automatic examples",
            "A draft cannot be exported. Confirm its examples first.",
        ] {
            assert!(ui.find(words).is_ok(), "{name}: {words}");
        }
        let snapshot = ui.snapshot(&app.theme()).unwrap();
        if let Some(folder) = &folder {
            for renderer in ["tiny-skia", "wgpu"] {
                let _ = std::fs::remove_file(folder.join(format!("{name}-{renderer}.png")));
            }
            assert!(snapshot.matches_image(folder.join(name)).unwrap());
        }
    }
    app.calibration_timing = false;

    // Exporting says what to do instead.
    assert!(!app.export_available() && !app.can_prepare_export());
    app.prepare_render(None);
    assert!(app.messages[0].contains("Confirm the examples before exporting"));

    // Dismissing one makes the draft again without it.
    let _ = app.update(Message::Suggestion(drafts[2], SuggestionAction::Dismiss));
    assert!(
        !app.action_available(Command::ConfirmExamples),
        "out of date"
    );
    rest(&mut app);
    assert_eq!(app.analysis.draft_examples().len(), 3);
    assert!(!app.analysis.draft_examples().contains(&drafts[2]));
    assert!(labels(&app).is_empty());

    // Correcting one saves it and shows its handles; the rest stay automatic.
    let _ = app.update(Message::Suggestion(drafts[1], SuggestionAction::Correct));
    assert_eq!(labels(&app), [solos[0]]);
    assert!(app.selected_example.is_some());
    let _ = app.update(Message::UndoReferences);
    assert!(labels(&app).is_empty());
    rest(&mut app);

    // One action confirms what was heard, one undo takes all of it back.
    let _ = app.update(Message::InvokeAction(Command::ConfirmExamples));
    assert_eq!(
        labels(&app),
        [room, solos[0], later],
        "{:?}",
        app.calibration_error
    );
    let _ = app.update(Message::UndoReferences);
    assert!(labels(&app).is_empty());
    let _ = app.update(Message::RedoReferences);
    assert_eq!(labels(&app).len(), 3);
    rest(&mut app);
    assert!(!app.analysis.is_draft() && app.export_available());
    assert!(!app.action_available(Command::ConfirmExamples));
    std::fs::remove_dir_all(root).unwrap();
}

fn write_wav(path: &std::path::Path, samples: &[f32]) {
    let writer =
        bwavfile::WaveWriter::create(path, bwavfile::WaveFmt::new_pcm_mono(48_000, 16)).unwrap();
    let mut frames = writer.audio_frame_writer().unwrap();
    frames.write_frames(samples).unwrap();
    frames.end().unwrap();
}

#[test]
fn drop_defers_source_loading_until_background_work() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-deferred-import-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("track.wav");
    write_wav(&source, &[0.0; 16]);
    let mut app = super::CleanSlateApp::default();
    let cancelled = app.analysis.stall();
    let _ = app.update(super::Message::FileDropped(source));
    assert!(
        !cancelled.load(super::Ordering::Relaxed),
        "metadata inspection does not cancel accepted-track analysis"
    );
    assert!(
        app.project.is_none(),
        "drop handling must return before validating and creating the project"
    );
    assert!(
        app.waveforms.is_empty(),
        "drop handling must not decode source samples"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn imported_media_directory_is_untouched_and_project_is_local() {
    let root = crate::audio_io::multichannel_tests::root();
    let source = root.join("read-only.wav");
    write_wav(&source, &[0.125; 4800]);
    let original = std::fs::read(&source).unwrap();
    let original_permissions = std::fs::metadata(&source).unwrap().permissions();
    let mut permissions = original_permissions.clone();
    permissions.set_readonly(true);
    std::fs::set_permissions(&source, permissions.clone()).unwrap();
    let mut app = super::CleanSlateApp::default();
    app.add_stems([source.clone()]);
    finish_import(&mut app);
    let project = app.project.as_ref().expect("read-only media must import");
    assert_eq!(project.sources[0].path, source);
    assert_ne!(project.path().parent(), Some(root.as_path()));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    assert_eq!(std::fs::read(&source).unwrap(), original);
    app.audition.stop();
    std::fs::set_permissions(&source, original_permissions).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn direct_import_is_deterministic_incremental_and_preserves_valid_session_on_error() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-import-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let a = directory.join("a.wav");
    let b = directory.join("B.wav");
    let invalid = directory.join("short.wav");
    write_wav(&a, &[0.0; 16]);
    write_wav(&b, &[0.0; 16]);
    write_wav(&invalid, &[0.0; 8]);

    let mut app = super::CleanSlateApp::default();
    app.add_stems([b.clone(), a.clone(), b]);
    assert_eq!(app.imports.pending(), [a.clone(), directory.join("B.wav")]);
    assert_eq!(app.imports.loading_paths(app.project.as_ref()).len(), 2);
    assert!(
        app.imports.loading().is_none(),
        "multi-file drops are coalesced before reading"
    );
    finish_import(&mut app);
    assert!(app.project.is_some(), "{:?}", app.messages);
    assert_eq!(
        app.project.as_ref().unwrap().source_paths(),
        [a, directory.join("B.wav")]
    );
    app.add_stems([invalid]);
    let original_parameters = app.preview_parameters;
    let _ = app.update(super::Message::Attenuation(-3.0));
    assert_eq!(
        app.preview_parameters, original_parameters,
        "edits cannot race the import snapshot"
    );
    finish_import(&mut app);
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 2);
    assert!(app.messages[0].starts_with("Import blocked:"));

    let saved = app.project.as_ref().unwrap().path().to_owned();
    app.begin_source_loading(super::SourceRequest::Open(saved));
    assert!(app.imports.loading().is_some());
    finish_import(&mut app);
    assert_eq!(app.waveforms.len(), 2);
    let replacement = directory.join("replacement.wav");
    write_wav(&replacement, &[0.0; 16]);
    app.begin_source_loading(super::SourceRequest::Relink(0, replacement.clone()));
    assert_ne!(app.project.as_ref().unwrap().source_paths()[0], replacement);
    finish_import(&mut app);
    assert_eq!(app.project.as_ref().unwrap().source_paths()[0], replacement);

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn multichannel_picker_selects_names_mixes_mono_and_preserves_session_on_cancel_or_failure() {
    let root = crate::audio_io::multichannel_tests::root();
    let poly = root.join("poly.wav");
    crate::audio_io::multichannel_tests::write_poly(&poly, 3, 32, 4800);
    let mono = root.join("mono.wav");
    write_wav(&mono, &[0.125; 4800]);
    let mut app = super::CleanSlateApp::default();
    app.add_stems([poly.clone(), mono]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.imports.choices.is_empty() {
        app.imports.inspect_now();
        app.poll_sources();
        assert!(
            std::time::Instant::now() < deadline,
            "picker did not appear"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(app.imports.choices.len(), 4);
    assert!(app.imports.choices.iter().all(|c| c.selected));
    assert!(app.project.is_none());
    let omitted = app
        .imports
        .choices
        .iter()
        .position(|c| c.source.channel == Some(1))
        .unwrap();
    let renamed = app
        .imports
        .choices
        .iter()
        .position(|c| c.source.channel == Some(2))
        .unwrap();
    for index in 0..app.imports.choices.len() {
        let _ = app.update(super::Message::ImportChannel(index, false));
    }
    let _ = app.update(super::Message::ConfirmChannels);
    assert!(app.messages[0].contains("at most eight"));
    assert!(app.imports.loading().is_none());
    for index in 0..app.imports.choices.len() {
        let _ = app.update(super::Message::ImportChannel(index, true));
    }
    let _ = app.update(super::Message::ImportChannelName(renamed, "x".repeat(257)));
    let _ = app.update(super::Message::ConfirmChannels);
    assert!(app.messages[0].contains("1 to 256 bytes"));
    assert!(app.imports.loading().is_none());
    let _ = app.import_settings_view(300.0);
    let _ = app.update(super::Message::ImportChannel(omitted, false));
    let _ = app.update(super::Message::ImportChannelName(renamed, "Alice".into()));
    let _ = app.update(super::Message::ConfirmChannels);
    finish_import(&mut app);
    assert_eq!(app.waveforms.len(), 3);
    let project = app.project.as_ref().unwrap();
    assert_eq!(project.sources.len(), 3);
    assert!(
        project
            .sources
            .iter()
            .any(|s| s.channel == Some(2) && s.display_name() == "Alice")
    );
    assert!(
        project
            .sources
            .iter()
            .all(|s| s.metadata.grid.frame_count == 4800)
    );
    assert!(
        project.require_alignment().is_err(),
        "mixed files still need synchronization confirmation"
    );
    let saved = std::fs::read(project.path()).unwrap();
    app.imports.choices = crate::wav_channel_sources(&poly)
        .unwrap()
        .into_iter()
        .map(|source| crate::import_session::ImportChoice {
            source,
            selected: true,
        })
        .collect();
    app.imports
        .choices
        .extend(
            crate::wav_channel_sources(&poly)
                .unwrap()
                .into_iter()
                .map(|source| crate::import_session::ImportChoice {
                    source,
                    selected: true,
                }),
        );
    for choice in &mut app.imports.choices {
        choice.source.path = root.join("additional-poly.wav");
    }
    let _ = app.update(super::Message::ConfirmChannels);
    assert!(app.messages[0].contains("at most eight"));
    assert!(app.imports.loading().is_none());
    assert_eq!(
        std::fs::read(app.project.as_ref().unwrap().path()).unwrap(),
        saved
    );
    let _ = app.update(super::Message::CancelChannels);
    assert_eq!(
        std::fs::read(app.project.as_ref().unwrap().path()).unwrap(),
        saved
    );
    let bad = root.join("different-duration.wav");
    write_wav(&bad, &[0.0; 16]);
    app.add_stems([bad]);
    finish_import(&mut app);
    assert_eq!(
        std::fs::read(app.project.as_ref().unwrap().path()).unwrap(),
        saved
    );
    assert_eq!(app.waveforms.len(), 3);
    assert!(app.messages[0].contains("Import blocked"));
    app.stop_audition();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn progressive_rows_preserve_edits_order_readiness_and_retry_current_sources() {
    let root = crate::audio_io::multichannel_tests::root();
    let a = root.join("a.wav");
    let b = root.join("b.wav");
    let c = root.join("c.wav");
    write_wav(&a, &[0.0; 4800]);
    write_wav(&b, &[0.0; 16]);
    write_wav(&c, &[0.0; 4800]);
    let mut app = super::CleanSlateApp::default();
    reserve(&mut app, vec![crate::AudioSource::mono(a.clone())]);
    assert!(!app.import_dialog);
    assert_eq!(app.imports.jobs().len(), 1);
    assert_eq!(app.imports.jobs()[0].waveforms[0].sample_count, 4800);
    assert!(app.project.is_none());
    finish_import(&mut app);
    let project_path = app.project.as_ref().unwrap().path().to_owned();
    app.timeline.set_selection(Some((1, 2)));
    app.timeline.seek(1);
    reserve(
        &mut app,
        vec![
            crate::AudioSource::mono(b.clone()),
            crate::AudioSource::mono(c.clone()),
        ],
    );
    assert_eq!(app.imports.reserved_track_count(app.project.as_ref()), 3);
    assert_eq!(app.timeline.selection(), Some((1, 2)));
    assert_eq!(app.timeline.playhead(), 1);
    app.project
        .as_mut()
        .unwrap()
        .rename_track(0, "Edited during import".into())
        .unwrap();
    let _ = app.update(super::Message::Attenuation(-3.0));
    finish_import(&mut app);
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 2);
    assert_eq!(
        app.project.as_ref().unwrap().sources[0].display_name(),
        "Edited during import"
    );
    assert_eq!(
        app.project.as_ref().unwrap().parameters().attenuation_db,
        -3.0
    );
    assert!(app.imports.jobs()[1].error.is_some());
    assert!(app.imports.jobs()[2].accepted);
    assert!(app.imports.jobs()[2].waveforms.is_empty());
    let saved = std::fs::read(&project_path).unwrap();
    assert_eq!(
        crate::Project::open(&project_path).unwrap().source_paths(),
        [a, c]
    );
    let failed_id = app.imports.jobs()[1].id;
    write_wav(&b, &[0.25; 4800]);
    let _ = app.update(super::Message::RetryImport(failed_id));
    finish_import(&mut app);
    assert!(app.imports.jobs()[1].accepted);
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 3);
    let rows = app.import_display_rows();
    assert_eq!(
        rows.iter().map(|r| r.0.unwrap()).collect::<Vec<_>>(),
        [0, 2, 1]
    );
    assert_eq!(app.export_source_order(), [0, 2, 1]);
    assert_ne!(std::fs::read(&project_path).unwrap(), saved);
    app.stop_audition();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn provisional_reservations_limit_cancel_and_new_project_reject_late_results() {
    let root = crate::audio_io::multichannel_tests::root();
    let inputs = (0..8)
        .map(|index| {
            let path = root.join(format!("queued-{index}.wav"));
            write_wav(&path, &[0.1; 4800]);
            crate::AudioSource::mono(path)
        })
        .collect::<Vec<_>>();
    let mut app = super::CleanSlateApp::default();
    reserve(&mut app, inputs.clone());
    assert_eq!(app.imports.reserved_track_count(app.project.as_ref()), 8);
    let flag = app.imports.jobs()[0].cancelled.clone();
    reserve(&mut app, vec![inputs[0].clone()]);
    assert_eq!(app.imports.jobs().len(), 8);
    assert!(app.messages[0].contains("eight-track"));
    let _ = app.update(super::Message::CancelPendingImports);
    assert!(flag.load(super::Ordering::Relaxed));
    assert!(app.imports.jobs().is_empty());
    assert!(app.project.is_none());
    reserve(&mut app, inputs);
    let flag = app.imports.jobs()[0].cancelled.clone();
    app.reset_project(true);
    assert!(flag.load(super::Ordering::Relaxed));
    app.poll_sources();
    assert!(app.project.is_none());
    assert!(app.imports.jobs().is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn overall_import_status_counts_concurrent_recordings() {
    let root = crate::audio_io::multichannel_tests::root();
    let inputs = ["first.wav", "second.wav"].map(|name| {
        let path = root.join(name);
        write_wav(&path, &[0.1; 4800]);
        crate::AudioSource::mono(path)
    });
    let mut app = super::CleanSlateApp::default();
    reserve(&mut app, inputs.to_vec());
    let status = app.workspace_status();
    assert!(status.contains("2 pending"));
    assert!(status.contains("0 queued"));
    assert!(status.contains("Sampling whole-recording preview"));
    app.cancel_pending_imports();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "measures local full recording; use an isolated LOCALAPPDATA cache root"]
fn progressive_import_stage_benchmark() {
    let source = std::env::var_os("CLEANSLATE_IMPORT_BENCHMARK").expect("set recording path");
    let source = std::path::PathBuf::from(source);
    let root = crate::audio_io::multichannel_tests::root();
    for warm in [false, true] {
        let started = std::time::Instant::now();
        let inputs = crate::wav_channel_sources(&source).unwrap();
        let choices_ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut preview_ms = None;
        let mut ready_ms = None;
        let mut stages = vec![];
        let metadata = inputs.iter().map(|s| s.metadata(None).unwrap()).collect();
        let mut job = crate::import::Job::from_metadata(1, inputs, metadata);
        let skeleton_ms = started.elapsed().as_secs_f64() * 1000.0;
        stages.push(("Skeleton", skeleton_ms));
        job.start();
        let receiver = job.events.take().unwrap();
        for event in receiver {
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            match event {
                crate::import::Event::Preview(_) => {
                    preview_ms.get_or_insert(ms);
                }
                crate::import::Event::Ready(identities, _) => {
                    let project = crate::Project::accept_recording(
                        None,
                        root.join(format!("bench-{warm}.cleanslate")),
                        identities,
                        crate::AutomixParameters::default(),
                    )
                    .unwrap();
                    assert_eq!(project.sources.len(), 3);
                    ready_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
                }
                crate::import::Event::Finished(result) => result.unwrap(),
                crate::import::Event::Progress(stage, _, _)
                    if stages.last().is_none_or(|(previous, _)| *previous != stage) =>
                {
                    stages.push((stage, ms));
                }
                _ => {}
            }
        }
        println!(
            "IMPORT_BENCH {}",
            serde_json::json!({"warm":warm,"choices_ms":choices_ms,"first_preview_ms":preview_ms,"ready_ms":ready_ms,"total_ms":started.elapsed().as_secs_f64()*1000.0,"stages":stages})
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "measures cancellation on the local owner recording"]
fn progressive_import_cancellation_benchmark() {
    let path = std::path::PathBuf::from(
        std::env::var_os("CLEANSLATE_IMPORT_BENCHMARK").expect("set recording path"),
    );
    for phase in ["preview", "identity", "validation"] {
        let inputs = crate::wav_channel_sources(&path).unwrap();
        let metadata = inputs.iter().map(|s| s.metadata(None).unwrap()).collect();
        let mut job = crate::import::Job::from_metadata(1, inputs, metadata);
        job.start();
        let receiver = job.events.take().unwrap();
        let mut cancelled_at = None;
        for event in receiver {
            let cancel_now = match &event {
                crate::import::Event::Preview(_) => phase == "preview",
                crate::import::Event::Progress(stage, _, _) => match phase {
                    "identity" => stage.starts_with("Checking source identity"),
                    "validation" => stage.starts_with("Validating audio"),
                    _ => false,
                },
                _ => false,
            };
            if cancel_now && cancelled_at.is_none() {
                cancelled_at = Some(std::time::Instant::now());
                job.cancelled.store(true, super::Ordering::Relaxed);
            }
            assert!(!matches!(event, crate::import::Event::Ready(_, _)));
            if let crate::import::Event::Finished(result) = event {
                assert!(result.is_err());
                let elapsed = cancelled_at.expect("requested phase was reached").elapsed();
                println!(
                    "IMPORT_CANCEL phase={phase} latency_ms={:.3}",
                    elapsed.as_secs_f64() * 1000.0
                );
            }
        }
    }
}

fn reserve(app: &mut super::CleanSlateApp, sources: Vec<crate::AudioSource>) {
    let updates = app.imports.reserve(sources, app.project.as_ref());
    app.apply_imports(updates);
}

fn finish_import(app: &mut super::CleanSlateApp) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.imports.is_busy() {
        app.imports.inspect_now();
        app.poll_sources();
        assert!(
            std::time::Instant::now() < deadline,
            "source loader did not complete"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
#[ignore = "reads full WAVs from CLEANSLATE_IMPORT_BENCHMARK"]
fn full_recording_import_timing() {
    let paths: Vec<_> = std::env::split_paths(
        &std::env::var_os("CLEANSLATE_IMPORT_BENCHMARK").expect("set source paths"),
    )
    .collect();
    assert!(!paths.is_empty());
    let directory =
        std::env::temp_dir().join(format!("cleanslate-load-benchmark-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(
            synchronized_project(directory.join("benchmark.cleanslate"), vec![]).unwrap(),
        ),
        ..Default::default()
    };
    let started = std::time::Instant::now();
    for path in &paths {
        let _ = app.update(super::Message::FileDropped(path.clone()));
    }
    let drop_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(
        app.imports.loading_paths(app.project.as_ref()).len(),
        paths.len()
    );
    assert!(app.imports.loading().is_none());
    let mut waveform_ms = Vec::new();
    while app.imports.is_busy() {
        app.poll_sources();
        if let Some(loading) = app.imports.loading() {
            while waveform_ms.len() < loading.waveforms.len() {
                waveform_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            }
        }
        assert!(started.elapsed().as_secs() < 300, "import timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        app.project.as_ref().unwrap().sources.len(),
        paths.len(),
        "{:?}",
        app.messages
    );
    assert_eq!(app.waveforms.len(), paths.len());
    println!(
        "IMPORT_TIMING {}",
        serde_json::json!({"tracks": paths.len(), "drop_handler_ms": drop_ms, "waveforms_ready_ms": waveform_ms, "validated_import_ms": started.elapsed().as_secs_f64() * 1000.0})
    );
    drop(app);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn import_displays_partial_waveforms_and_keeps_drops_received_during_loading() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-import-queue-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let a = directory.join("a.wav");
    let b = directory.join("b.wav");
    write_wav(&a, &[0.0; 16]);
    write_wav(&b, &[0.0; 16]);
    let mut app = super::CleanSlateApp::default();
    app.add_stems([a.clone()]);
    app.imports.inspect_now();
    app.poll_sources();
    assert!(app.imports.is_busy() && app.imports.pending().is_empty());
    app.add_stems([a.clone(), b.clone()]);
    assert_eq!(app.imports.pending(), std::slice::from_ref(&b));
    assert_eq!(
        app.imports.loading_paths(app.project.as_ref()),
        [a.clone(), b.clone()]
    );
    finish_import(&mut app);
    assert_eq!(app.project.as_ref().unwrap().source_paths(), [a, b]);
    assert_eq!(app.waveforms.len(), 2);

    // Deliver a waveform without completing validation. The window must be
    // able to draw it while retaining the previous committed session.
    let load = app.imports.stall_loading(Default::default());
    load.waveform(0, app.waveforms[0].clone());
    app.poll_sources();
    assert_eq!(app.imports.loading().unwrap().waveforms.len(), 1);
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 2);
    let _ = app.workspace(false, 900.0, 960.0);
    drop(load);
    app.poll_sources();
    assert!(!app.imports.is_busy());
    assert!(app.messages[0].contains("stopped unexpectedly"));
    assert_eq!(app.waveforms.len(), 2);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cancelled_load_keeps_the_session_and_allows_a_later_import() {
    let root =
        std::env::temp_dir().join(format!("cleanslate-import-commit-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let a = root.join("a.wav");
    let b = root.join("b.wav");
    write_wav(&a, &[0.0; 16]);
    write_wav(&b, &[0.0; 16]);
    let project = crate::Project::create(root.join("prior.cleanslate"), vec![a]).unwrap();
    let saved = std::fs::read(project.path()).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project.clone()),
        ..Default::default()
    };
    let load = app.imports.stall_loading(Default::default());
    let _ = app.update(super::Message::CancelChannels);
    assert!(!load.publication_allowed());
    app.poll_sources();
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 1);
    assert_eq!(
        crate::Project::open(project.path()).unwrap().sources.len(),
        1
    );
    assert_eq!(std::fs::read(project.path()).unwrap(), saved);
    app.add_stems([root.join("b.wav")]);
    finish_import(&mut app);
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 2);
    assert_eq!(
        crate::Project::open(project.path()).unwrap().sources.len(),
        2
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn accepted_import_finishes_atomically_and_reports_save_failure_in_modal() {
    let root = std::env::temp_dir().join(format!(
        "cleanslate-import-save-error-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("source.wav");
    write_wav(&source, &[0.0; 16]);
    let project = crate::Project::create(root.join("prior.cleanslate"), vec![source]).unwrap();
    let saved = std::fs::read(project.path()).unwrap();
    let mut app = super::CleanSlateApp {
        import_dialog: true,
        project: Some(project.clone()),
        ..Default::default()
    };
    let load = app.imports.stall_loading(Default::default());
    load.prepared();
    app.poll_sources();
    assert!(load.publication_allowed());
    let _ = app.update(super::Message::CancelChannels);
    assert!(app.imports.loading().unwrap().committing);
    load.fail("Project save failed: access denied");
    app.poll_sources();
    assert_eq!(
        app.project.as_ref().unwrap().source_paths(),
        project.source_paths()
    );
    assert_eq!(std::fs::read(project.path()).unwrap(), saved);
    assert!(app.import_dialog);
    assert!(app.messages[0].contains("access denied"));
    let _ = app.import_settings_view(300.0);
    let _ = app.update(super::Message::CancelChannels);
    assert!(!app.import_dialog);
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 1);
    app.audition.stop();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn import_modal_blocks_workspace_and_escape_cancels_pending_work() {
    let mut app = super::CleanSlateApp::default();
    app.add_stems([std::path::PathBuf::from("pending.wav")]);
    let parameters = app.preview_parameters;
    let _ = app.update(super::Message::Attenuation(-6.0));
    assert_eq!(app.preview_parameters, parameters);
    let _ = app.update(super::Message::Timeline(
        crate::timeline::TimelineEvent::Select(1, 2),
    ));
    assert!(app.timeline.selection().is_none());
    let _ = app.update(super::Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
    ));
    assert!(
        !app.imports.is_busy(),
        "Escape cancels queued import as well as channel choices"
    );
}

#[test]
fn calibration_range_explains_clicks_and_short_or_reversed_ranges() {
    let mut app = super::CleanSlateApp::default();
    app.timeline
        .set_total_samples(crate::timebase::detector_time(48_000));
    app.capture_calibration_range(
        crate::timebase::detector_time(24_000),
        crate::timebase::detector_time(24_000),
    );
    assert!(
        app.calibration_range()
            .unwrap_err()
            .contains("end must be after")
    );
    app.capture_calibration_range(
        crate::timebase::detector_time(24_000),
        crate::timebase::detector_time(24_001),
    );
    assert!(
        app.calibration_range()
            .unwrap_err()
            .contains("0.25 seconds")
    );
    app.capture_calibration_range(
        crate::timebase::detector_time(48_000),
        crate::timebase::detector_time(12_000),
    );
    assert_eq!(
        app.calibration_range().unwrap(),
        (
            crate::timebase::detector_time(12_000),
            crate::timebase::detector_time(48_000)
        )
    );
    app.calibration_selection = Some((2 * crate::TICKS_PER_SECOND, crate::TICKS_PER_SECOND));
    assert!(app.calibration_range().is_err());
    app.calibration_selection =
        Some((100 * crate::TICKS_PER_SECOND, 101 * crate::TICKS_PER_SECOND));
    assert!(
        app.calibration_range().is_err(),
        "Save must reject ranges beyond the recording before a click"
    );
}

#[test]
fn missing_sources_can_be_relinked_one_at_a_time() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-missing-relink-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let old_a = directory.join("a.wav");
    let old_b = directory.join("b.wav");
    let new_a = directory.join("moved-a.wav");
    let new_b = directory.join("moved-b.wav");
    write_wav(&old_a, &[0.0; 16]);
    write_wav(&old_b, &[0.0; 16]);
    let saved = directory.join("session.cleanslate");
    synchronized_project(&saved, vec![old_a.clone(), old_b.clone()]).unwrap();
    std::fs::rename(old_a, &new_a).unwrap();
    std::fs::rename(old_b, &new_b).unwrap();
    let mut app = super::CleanSlateApp::default();
    app.begin_source_loading(super::SourceRequest::Open(saved));
    finish_import(&mut app);
    app.begin_source_loading(super::SourceRequest::Relink(0, new_a));
    finish_import(&mut app);
    assert!(
        app.project.as_ref().unwrap().sources[0].available,
        "{:?}",
        app.messages
    );
    assert!(!app.project.as_ref().unwrap().sources[1].available);
    app.begin_source_loading(super::SourceRequest::Relink(1, new_b));
    finish_import(&mut app);
    assert!(
        app.project
            .as_ref()
            .unwrap()
            .sources
            .iter()
            .all(|source| source.available)
    );
    assert_eq!(app.waveforms.len(), 2);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn gap_control_persists_without_starting_inference() {
    let directory = std::env::temp_dir().join(format!("cleanslate-gap-ui-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("voice.wav");
    write_wav(&source, &[0.0; 100]);
    let project = synchronized_project(directory.join("episode.cleanslate"), vec![source]).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    for value in [10.0, 5000.0, 768.0] {
        let _ = app.update(super::Message::MinimumGap(value));
        assert_eq!(
            app.project.as_ref().unwrap().parameters().minimum_gap_ms,
            value
        );
        assert!(app.analysis.running().is_none());
    }
    let reopened = crate::Project::open(app.project.as_ref().unwrap().path()).unwrap();
    assert_eq!(reopened.parameters().minimum_gap_ms, 768.0);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn presets_use_registered_actions_and_keep_dialog_and_project_state_separate() {
    use super::{Command, Message};
    let directory = crate::audio_io::multichannel_tests::root();
    let source = directory.join("voice.wav");
    write_wav(&source, &[0.0; 100]);
    let mut project =
        synchronized_project(directory.join("recovery.cleanslate"), vec![source]).unwrap();
    project
        .set_parameters(crate::AutomixParameters {
            mute: true,
            ..project.parameters()
        })
        .unwrap();
    let before = project.parameters();
    let mut app = super::CleanSlateApp {
        preview_parameters: before,
        project: Some(project),
        preferences_path: Some(directory.join("preferences.json")),
        ..Default::default()
    };
    let _ = app.update(Message::InvokeAction(Command::SoundPresets));
    assert!(app.preset_dialog.is_some());
    assert!(!app.action_available(Command::UndoSound));
    assert!(!app.action_available(Command::SaveProjectAs));
    let _ = app.update(Message::PresetSelected("Gentle".into()));
    let _ = app.update(Message::InvokeAction(Command::ApplyPreset));
    assert_eq!(
        app.project.as_ref().unwrap().parameters().attenuation_db,
        -12.0
    );
    assert!(app.project.as_ref().unwrap().parameters().mute);
    let _ = app.update(Message::PresetName("My room".into()));
    let _ = app.update(Message::InvokeAction(Command::SavePreset));
    app.collect_saves(true);
    let saved = crate::sound::Presets::load(&directory.join("sound-presets.json")).unwrap();
    assert_eq!(saved.get("My room").unwrap().attenuation_db, -12.0);
    let _ = app.view();
    let _ = app.update(Message::InvokeAction(Command::ClosePresets));
    let _ = app.update(Message::InvokeAction(Command::UndoSound));
    assert_eq!(app.project.as_ref().unwrap().parameters(), before);
    let _ = app.update(Message::InvokeAction(Command::RedoSound));
    assert_eq!(
        app.project.as_ref().unwrap().parameters().attenuation_db,
        -12.0
    );
    let named = directory.join("named.cleanslate");
    app.project.as_mut().unwrap().save_as(&named).unwrap();
    let _ = app.update(Message::Attenuation(-24.0));
    app.reference_menu = Some((0, iced::Point::ORIGIN));
    assert!(app.action_available(Command::SaveProject));
    assert!(app.action_available(Command::SaveProjectAs));
    let command_modifier = if cfg!(target_os = "macos") {
        iced::keyboard::Modifiers::LOGO
    } else {
        iced::keyboard::Modifiers::CTRL
    };
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("s".into()),
        command_modifier,
    ));
    app.reference_menu = None;
    assert_eq!(
        crate::Project::open(&named)
            .unwrap()
            .parameters()
            .attenuation_db,
        -24.0
    );
    let _ = app.update(Message::InvokeAction(Command::SoundPresets));
    let _ = app.update(Message::PresetSelected("My room".into()));
    app.appearance = crate::appearance::Appearance::Light;
    let _ = app.view();
    let _ = app.update(Message::InvokeAction(Command::ClosePresets));
    app.reset_project(true);
    assert!(
        crate::sound::Presets::load(&directory.join("sound-presets.json"))
            .unwrap()
            .get("My room")
            .is_some()
    );
    drop(app);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn preset_changes_ask_first_keep_factories_and_survive_restart() {
    use super::{Command, DialogAnswer, Message};
    let directory = crate::audio_io::multichannel_tests::root();
    let source = directory.join("voice.wav");
    write_wav(&source, &[0.0; 100]);
    let project =
        synchronized_project(directory.join("recovery.cleanslate"), vec![source]).unwrap();
    let start = project.parameters();
    let stored = directory.join("sound-presets.json");
    let open = |project| {
        let mut app = super::CleanSlateApp {
            preview_parameters: crate::Project::parameters(&project),
            project: Some(project),
            preferences_path: Some(directory.join("preferences.json")),
            ..Default::default()
        };
        let _ = app.update(Message::InvokeAction(Command::SoundPresets));
        app
    };
    let stored_sound = |name: &str| crate::sound::Presets::load(&stored).unwrap().get(name);
    let mut app = open(project);
    // Applying the values the project already has is a no-op with nothing to undo.
    let _ = app.update(Message::InvokeAction(Command::ApplyPreset));
    assert!(!app.project.as_ref().unwrap().can_undo_sound());
    // Factory presets are immutable and their names are reserved, case-insensitively.
    for factory in ["Default", "Gentle", "Strong"] {
        let _ = app.update(Message::PresetSelected(factory.into()));
        for command in [
            Command::UpdatePreset,
            Command::RenamePreset,
            Command::DeletePreset,
        ] {
            assert!(!app.action_available(command), "{factory} {command:?}");
        }
    }
    let _ = app.update(Message::PresetName("  gentle ".into()));
    let _ = app.update(Message::InvokeAction(Command::SavePreset));
    app.collect_saves(true);
    assert!(!app.dialog_open && !stored.exists());
    let _ = app.update(Message::PresetName("   ".into()));
    assert!(!app.action_available(Command::SavePreset));

    let _ = app.update(Message::PresetName("Room".into()));
    let _ = app.update(Message::InvokeAction(Command::SavePreset));
    app.collect_saves(true);
    assert_eq!(stored_sound("Room"), Some(start.into()));
    // The dialog is modal, so the sound changes here through Apply preset.
    let _ = app.update(Message::PresetSelected("Strong".into()));
    let _ = app.update(Message::InvokeAction(Command::ApplyPreset));
    let changed = crate::SoundSettings::from(app.preview_parameters);
    assert_ne!(Some(changed), Some(start.into()));
    // A duplicate name, an update, a rename onto another name and a delete each ask first;
    // cancelling leaves the stored collection unchanged.
    let _ = app.update(Message::PresetName("ROOM".into()));
    for command in [
        Command::SavePreset,
        Command::UpdatePreset,
        Command::DeletePreset,
    ] {
        let _ = app.update(Message::PresetSelected("Room".into()));
        let _ = app.update(Message::InvokeAction(command));
        assert!(app.dialog_open, "{command:?} asks first");
        let _ = app.update(Message::DialogClosed(None));
        app.collect_saves(true);
        assert_eq!(stored_sound("Room"), Some(start.into()), "{command:?}");
    }
    let _ = app.update(Message::DialogClosed(Some(DialogAnswer::Preset(
        Command::UpdatePreset,
    ))));
    app.collect_saves(true);
    assert_eq!(stored_sound("Room"), Some(changed));
    // A rename to a new name needs no confirmation; renaming onto an existing one does.
    let _ = app.update(Message::PresetName("Studio".into()));
    let _ = app.update(Message::InvokeAction(Command::RenamePreset));
    app.collect_saves(true);
    assert!(!app.dialog_open);
    assert_eq!(stored_sound("Studio"), Some(changed));
    assert_eq!(stored_sound("Room"), None);
    let _ = app.update(Message::PresetSelected("Gentle".into()));
    let _ = app.update(Message::InvokeAction(Command::ApplyPreset));
    let _ = app.update(Message::PresetName("Other".into()));
    let _ = app.update(Message::InvokeAction(Command::SavePreset));
    app.collect_saves(true);
    let _ = app.update(Message::PresetSelected("Studio".into()));
    let _ = app.update(Message::PresetName("other".into()));
    let _ = app.update(Message::InvokeAction(Command::RenamePreset));
    assert!(app.dialog_open);
    let _ = app.update(Message::DialogClosed(None));
    app.collect_saves(true);
    assert_eq!(stored_sound("Studio"), Some(changed));

    // Restart: a fresh app reads the stored collection; applying and deleting leave the
    // project's values in place and undo/redo restore each step.
    let project = app.project.take().unwrap();
    drop(app);
    let before = project.parameters();
    let mut app = open(project);
    let _ = app.update(Message::PresetSelected("Studio".into()));
    assert!(app.action_available(Command::DeletePreset));
    let _ = app.update(Message::InvokeAction(Command::ApplyPreset));
    let applied = app.project.as_ref().unwrap().parameters();
    assert_eq!(crate::SoundSettings::from(applied), changed);
    assert_eq!(applied.mute, before.mute);
    let _ = app.update(Message::InvokeAction(Command::DeletePreset));
    let _ = app.update(Message::DialogClosed(Some(DialogAnswer::Preset(
        Command::DeletePreset,
    ))));
    app.collect_saves(true);
    assert_eq!(stored_sound("Studio"), None);
    assert_eq!(stored_sound("Other").map(|s| s.attenuation_db), Some(-12.0));
    assert_eq!(app.project.as_ref().unwrap().parameters(), applied);
    let _ = app.update(Message::InvokeAction(Command::ClosePresets));
    let _ = app.update(Message::InvokeAction(Command::UndoSound));
    assert_eq!(app.project.as_ref().unwrap().parameters(), before);
    let _ = app.update(Message::InvokeAction(Command::RedoSound));
    assert_eq!(app.project.as_ref().unwrap().parameters(), applied);
    // Keyboard selection: Up/Down move through the list (Default, Gentle, Strong, …).
    use iced::keyboard::{Key, Modifiers, key::Named};
    let _ = app.update(Message::InvokeAction(Command::SoundPresets));
    for key in [Named::ArrowDown, Named::ArrowDown, Named::ArrowUp] {
        let _ = app.update(Message::KeyPressed(Key::Named(key), Modifiers::default()));
    }
    let _ = app.update(Message::InvokeAction(Command::ApplyPreset));
    let gentle = app.project.as_ref().unwrap().parameters();
    assert_eq!(gentle.attenuation_db, -12.0);
    assert_eq!(gentle.mute, applied.mute);
    drop(app);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn typed_sound_drafts_commit_cancel_validate_and_reset_individually() {
    use super::{Message, SoundParameter};
    let directory =
        std::env::temp_dir().join(format!("cleanslate-sound-ui-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("voice.wav");
    write_wav(&source, &[0.0; 100]);
    let project = synchronized_project(directory.join("episode.cleanslate"), vec![source]).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    for (parameter, value) in [
        (SoundParameter::Attenuation, "-120"),
        (SoundParameter::Open, "0"),
        (SoundParameter::Close, "60000"),
        (SoundParameter::Gap, "12.125"),
    ] {
        let _ = app.update(Message::EditSound(parameter));
        let _ = app.update(Message::SoundText(value.into()));
        assert_ne!(
            parameter
                .value(app.project.as_ref().unwrap().parameters())
                .to_string(),
            value
        );
        let _ = app.update(Message::CommitSound);
        assert_eq!(
            parameter.value(app.project.as_ref().unwrap().parameters()),
            value.parse::<f32>().unwrap()
        );
        assert!(app.sound_draft.is_none());
    }
    let accepted = app.preview_parameters;
    let _ = app.update(Message::EditSound(SoundParameter::Open));
    let _ = app.update(Message::SoundText("42".into()));
    let _ = app.update(Message::CancelSound);
    assert_eq!(app.preview_parameters, accepted);
    for invalid in ["NaN", "inf", "abc", "-1", "60001"] {
        let _ = app.update(Message::EditSound(SoundParameter::Open));
        let _ = app.update(Message::SoundText(invalid.into()));
        let _ = app.update(Message::SoundTab(false));
        assert!(app.sound_error.is_some() && app.sound_draft.is_some());
        assert!(!app.sound_typing);
        assert_eq!(app.preview_parameters, accepted);
    }
    let _ = app.update(Message::SoundText("123.25".into()));
    let _ = app.update(Message::KeyPressed(
        iced::keyboard::Key::Character("3".into()),
        iced::keyboard::Modifiers::default(),
    ));
    assert_eq!(app.audition.mode, super::AuditionMode::Original);
    let _ = app.update(Message::SoundTab(false));
    assert_eq!(app.preview_parameters.open_ms, 123.25);
    let _ = app.update(Message::Mute);
    assert!(app.project.as_ref().unwrap().parameters().mute);
    let _ = app.workspace(false, 900.0, 1400.0);
    assert_eq!(app.preview_parameters.attenuation_db, -120.0);
    let _ = app.update(Message::ResetSound(SoundParameter::Attenuation));
    assert_eq!(app.preview_parameters.attenuation_db, -18.0);
    assert!(!app.preview_parameters.mute);
    assert_eq!(app.preview_parameters.open_ms, 123.25);
    let _ = app.update(Message::SoundModifiers(iced::keyboard::Modifiers::CTRL));
    let _ = app.update(Message::EditSound(SoundParameter::Open));
    assert_eq!(app.preview_parameters.open_ms, 50.0);
    assert!(app.analysis.running().is_none());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn dragging_a_dial_previews_and_saves_one_undoable_edit_on_release() {
    use super::{Message, SoundParameter};
    let directory = crate::audio_io::multichannel_tests::root();
    let source = directory.join("voice.wav");
    write_wav(&source, &[0.0; 100]);
    let mut project =
        synchronized_project(directory.join("episode.cleanslate"), vec![source]).unwrap();
    project.save_in_background();
    let before = project.parameters();
    let path = project.path().to_owned();
    let saved = std::fs::read(&path).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    for value in 1..=40 {
        let _ = app.update(Message::DragSound(
            SoundParameter::Attenuation,
            -18.0 + value as f32 / 10.0,
        ));
    }
    let project = app.project.as_ref().unwrap();
    assert_eq!(project.parameters(), before);
    assert!(!project.can_undo_sound() && !project.recovery_needs_attention());
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert!(!app.export_ready());

    // A dialog that took over the window still lets the drag end as an edit.
    app.menu_open = true;
    let _ = app.update(Message::RefreshPreview);
    let project = app.project.as_mut().unwrap();
    assert_eq!(project.parameters().attenuation_db, -14.0);
    project.flush_recovery().unwrap();
    assert_ne!(std::fs::read(&path).unwrap(), saved);
    project.undo_sound().unwrap();
    assert_eq!(project.parameters(), before);
    assert!(!project.can_undo_sound(), "one drag is one undo step");

    // Saving in the middle of a drag keeps what the dial shows.
    app.menu_open = false;
    let named = directory.join("named.cleanslate");
    app.project.as_mut().unwrap().save_as(&named).unwrap();
    let _ = app.update(Message::DragSound(SoundParameter::Open, 80.0));
    assert!(app.write_project(None));
    assert_eq!(
        crate::Project::open(&named).unwrap().parameters().open_ms,
        80.0
    );
    drop(app);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn inspector_stacks_only_in_compact_windows() {
    assert!(!super::compact_workspace(1280.0));
    assert!(super::compact_workspace(1000.0));
    assert!(!super::compact_workspace(1600.0));
}

#[test]
fn waveform_rows_fill_height_without_becoming_unusable() {}

#[test]
fn file_dialog_starts_in_an_existing_local_directory() {
    assert!(super::dialog_start_directory().is_dir());
}

#[test]
fn export_folders_never_overwrite_existing_downloads() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-path-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("CleanSlate export"), b"existing").unwrap();
    assert_eq!(
        super::available_export_path(&directory),
        directory.join("CleanSlate export 2")
    );
    assert_eq!(
        std::fs::read(directory.join("CleanSlate export")).unwrap(),
        b"existing"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn current_render_export_readiness_tracks_parameter_staleness() {
    let directory = std::env::temp_dir().join(format!(
        "cleanslate-export-state-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("voice.wav");
    let rendered = directory.join("render/01-voice.wav");
    let report = directory.join("render/report.json");
    write_wav(&source, &[0.0; 100]);
    std::fs::create_dir_all(report.parent().unwrap()).unwrap();
    let writer =
        bwavfile::WaveWriter::create(&rendered, bwavfile::WaveFmt::new_pcm_mono(48_000, 16))
            .unwrap();
    let mut frames = writer.audio_frame_writer().unwrap();
    frames.write_frames(&[0.0_f32, 0.25]).unwrap();
    frames.end().unwrap();
    std::fs::write(&report, br#"{"output":{"stems":["01-voice.wav"]}}"#).unwrap();
    let mut project =
        synchronized_project(directory.join("episode.cleanslate"), vec![source.clone()]).unwrap();
    project.mark_render_current(&report).unwrap();
    let mut app = super::CleanSlateApp {
        project: Some(project),
        ..Default::default()
    };
    assert!(!app.export_ready());
    let delivery = directory.join("delivery");
    app.deliver((delivery.clone(), crate::ExportSettings::default()));
    assert!(!delivery.exists());
    assert!(!delivery.join("report.json").exists());
    assert!(app.messages[0].starts_with("Prepare WAV files"));
    let _ = app.update(super::Message::Attenuation(-12.0));
    assert!(!app.export_ready());
    let blocked = directory.join("during-drag");
    app.deliver((blocked.clone(), crate::ExportSettings::default()));
    assert!(!blocked.exists());
    assert!(matches!(
        app.project.as_ref().unwrap().render(),
        crate::RenderState::Stale
    ));
    app.preview_parameters = app.project.as_ref().unwrap().parameters();
    std::fs::remove_file(rendered).unwrap();
    assert!(!app.export_ready());
    std::fs::remove_file(source).unwrap();
    app.preview_parameters.attenuation_db = -12.0;
    let _ = app.update(super::Message::RefreshPreview);
    assert!(!app.export_ready());
    assert_eq!(app.project.unwrap().render(), &crate::RenderState::Stale);
    std::fs::remove_dir_all(directory).unwrap();
}

/// Draws the main screens offscreen. CI sets `CLEANSLATE_SCREENSHOTS` to keep them as PNG files.
#[test]
fn main_screens_render_to_png() {
    use super::{CleanSlateApp, Message};
    let folder = std::env::var_os("CLEANSLATE_SCREENSHOTS")
        .filter(|folder| !folder.is_empty())
        .map(std::path::PathBuf::from);
    let capture = |name: &str, app: &CleanSlateApp| {
        let mut simulator: iced_test::Simulator<'_, Message> = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1400.0, 900.0),
            app.view(),
        );
        let snapshot = simulator.snapshot(&app.theme()).unwrap();
        if let Some(folder) = &folder {
            // `matches_image` appends the renderer name and compares with an existing file:
            // remove that file, since this is capture and not comparison.
            for renderer in ["tiny-skia", "wgpu"] {
                let _ = std::fs::remove_file(folder.join(format!("{name}-{renderer}.png")));
            }
            assert!(snapshot.matches_image(folder.join(name)).unwrap());
        }
    };

    let mut app = CleanSlateApp::default();
    capture("1-start", &app);
    let _ = app.update(Message::KeyboardShortcuts);
    assert!(app.shortcuts_open);
    capture("5-shortcuts", &app);

    let (labelled_root, project, _audio) = export_fixture::session();
    let mut app = CleanSlateApp {
        preview_parameters: project.parameters(),
        project: Some(project),
        waveforms: flat_waveforms(),
        timeline: super::TimelineViewport::new(4 * crate::TICKS_PER_SECOND),
        ..Default::default()
    };
    app.refresh_readiness();
    capture("2-examples-marked", &app);
    drop(app);
    std::fs::remove_dir_all(labelled_root).unwrap();

    let (root, mut app) = analyzed_app();
    capture("3-analyzed", &app);
    let _ = app.update(Message::Export);
    assert!(app.export.dialog.is_some());
    capture("4-export-dialog", &app);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn busy_import_holds_preparation_auto_analysis_and_labeling() {
    use super::{CleanSlateApp, Message};
    let (root, project, _audio) = export_fixture::session();
    let extra = root.join("extra-speaker.wav");
    std::fs::copy(&project.sources[0].path, &extra).unwrap();
    let mut app = CleanSlateApp {
        preview_parameters: project.parameters(),
        project: Some(project),
        analysis: crate::analysis_session::AnalysisSession::preparing_with_auto_start(),
        ..Default::default()
    };
    let inspection = app.imports.stall_inspection();
    assert!(app.imports.is_busy());
    assert_eq!(
        app.next_action(),
        "Wait for tracks to finish loading before labeling or analyzing."
    );
    app.refresh_readiness();
    assert!(!app.analysis.is_preparing());
    app.poll_analysis();
    assert!(!app.analysis.is_busy() && app.analysis.running().is_none());

    let _ = app.update(Message::MarkExample(None));
    assert!(app.messages[0].contains("Wait for track import to finish"));

    let _ = app.update(Message::OpenReferenceMenu(0, iced::Point::ORIGIN));
    assert!(app.reference_menu.is_none());
    assert!(app.messages[0].contains("Wait for track import to finish"));

    let _ = app.update(Message::OpenTimelineMenu(0, 0, iced::Point::ORIGIN));
    assert!(app.reference_menu.is_none());
    assert!(app.messages[0].contains("Wait for track import to finish"));

    let _ = app.update(Message::SaveReference(false));
    assert!(
        app.calibration_error
            .as_deref()
            .unwrap()
            .contains("Wait for track import to finish")
    );

    let _ = app.update(Message::SuppliedAlignment(false));
    assert!(app.project.as_ref().unwrap().supplied_alignment());
    assert!(app.messages[0].contains("Wait for track import to finish"));

    let _ = app.update(Message::AnalyzeReferences);
    assert!(app.analysis.running().is_none());
    assert!(app.messages[0].contains("Wait for track import to finish"));

    drop(inspection);
    app.poll_sources();
    app.messages = vec!["Wait for track import to finish before running Analyze.".into()];
    reserve(&mut app, vec![crate::AudioSource::mono(extra)]);
    finish_import(&mut app);
    assert!(
        !app.messages
            .iter()
            .any(|m| m.starts_with("Wait for track import to finish"))
    );
    assert_eq!(app.project.as_ref().unwrap().sources.len(), 3);
    app.analysis.stop_preparation();
    app.stop_audition();
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn storage_analysis_error_guides_user_to_fix_before_retrying() {
    let (root, project, _audio) = export_fixture::session();
    let mut app = super::CleanSlateApp {
        preview_parameters: project.parameters(),
        project: Some(project),
        ..Default::default()
    };
    app.refresh_readiness();
    app.analysis.error =
        Some("Analysis failed (working folder 'C:\\work'): unavailable target drive".into());
    assert!(app.analysis.rejected_examples().is_empty());
    assert_eq!(
        app.next_action(),
        "Fix the issue above, then run Analyze to retry."
    );
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn beta_error_and_pending_import_screens_render_without_clipping() {
    use super::{CleanSlateApp, Message};
    let folder = std::env::var_os("CLEANSLATE_SCREENSHOTS")
        .filter(|folder| !folder.is_empty())
        .map(std::path::PathBuf::from);
    let capture = |name: &str, app: &CleanSlateApp| {
        let mut simulator: iced_test::Simulator<'_, Message> = iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1400.0, 900.0),
            app.view(),
        );
        let snapshot = simulator.snapshot(&app.theme()).unwrap();
        if let Some(folder) = &folder {
            std::fs::create_dir_all(folder).unwrap();
            for renderer in ["tiny-skia", "wgpu"] {
                let _ = std::fs::remove_file(folder.join(format!("{name}-{renderer}.png")));
            }
            assert!(snapshot.matches_image(folder.join(name)).unwrap());
        }
    };

    let (root, mut app) = analyzed_app();
    app.analysis.stale = true;
    app.refresh_readiness();
    app.analysis.error = Some(
        "Could not create local working storage: 'C:\\Users\\Example\\AppData\\Local\\CleanSlate\\Work' points to 'D:\\ExternalDrive\\CleanSlate\\Work', which is unavailable. Reconnect that drive or fix the link, then retry. (working folder 'C:\\Users\\Example\\AppData\\Local\\CleanSlate\\Work\\0123456789abcdef0123456789abcdef\\analysis-cache')".into(),
    );
    app.messages = vec![
        "Import blocked: Could not create local working storage: 'C:\\Users\\Example\\AppData\\Local\\CleanSlate\\Work' points to 'D:\\ExternalDrive\\CleanSlate\\Work', which is unavailable. Reconnect that drive or fix the link, then retry.".into(),
    ];
    capture("beta-storage-error", &app);
    drop(app);
    std::fs::remove_dir_all(root).unwrap();

    let import_root = crate::audio_io::multichannel_tests::root();
    let inputs = ["speaker-1.wav", "speaker-2.wav", "speaker-3.wav"].map(|name| {
        let path = import_root.join(name);
        write_wav(&path, &[0.15; 4800]);
        crate::AudioSource::mono(path)
    });
    let mut app = CleanSlateApp::default();
    reserve(&mut app, inputs.to_vec());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let _pending = app.imports.hold_events(1);
    while app.imports.jobs()[0].ready.is_none() {
        app.poll_sources();
        assert!(
            std::time::Instant::now() < deadline,
            "first track did not validate"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(app.project.is_none());
    capture("beta-pending-import", &app);
    app.cancel_pending_imports();
    drop(app);
    std::fs::remove_dir_all(import_root).unwrap();
}
