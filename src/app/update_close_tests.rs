use super::*;
#[test]
fn customized_update_dialog_shortcuts_reuse_the_registered_action() {
    let mut app = CleanSlateApp {
        update_dialog: Some(UpdateDialog::default()),
        ..CleanSlateApp::default()
    };
    let key = keyboard::Key::Character("u".into());
    let binding = Binding::capture(&key, keyboard::Modifiers::CTRL).unwrap();
    app.shortcuts
        .assign(Command::CloseUpdate, Some(binding))
        .unwrap();
    let _ = app.update(Message::KeyPressed(key, keyboard::Modifiers::CTRL));
    assert!(app.update_dialog.is_none());
}
#[test]
fn close_waits_for_export_acknowledgment_and_updater_completion() {
    let mut app = CleanSlateApp::default();
    app.export.stall();
    assert!(app.close_workers_busy());
    let _ = app.update(Message::RequestClose(false));
    assert!(app.export.is_saving());
    app.export.abandon();
    app.update_dialog = Some(UpdateDialog {
        busy: true,
        ..UpdateDialog::default()
    });
    let _ = app.update(Message::UpdateAction(Command::CancelUpdate));
    assert!(
        app.close_workers_busy(),
        "cancel request is not worker acknowledgment"
    );
    let _ = app.update(Message::UpdateFinished(Err("cancelled".into())));
    assert!(!app.update_dialog.as_ref().unwrap().busy);
}
#[test]
fn one_native_dialog_opens_at_a_time_and_cancel_changes_nothing() {
    let mut app = CleanSlateApp::default();
    assert!(app.update(Message::ImportStems).units() > 0);
    assert!(app.dialog_open);
    assert_eq!(app.update(Message::OpenProject).units(), 0);
    assert_eq!(app.request_safe_close(false).units(), 0);
    let _ = app.update(Message::DialogClosed(None));
    assert!(!app.dialog_open && app.imports.loading().is_none());
    assert!(app.update(Message::OpenProject).units() > 0);
}
#[test]
fn every_platforms_close_answer_is_understood() {
    use rfd::MessageDialogResult::{Cancel, Custom, No, Yes};
    for (answer, save) in [
        (Yes, Some(true)),
        (Custom("Save".into()), Some(true)),
        (No, Some(false)),
        (Custom("Discard".into()), Some(false)),
        (Cancel, None),
        (Custom("Cancel".into()), None),
    ] {
        assert_eq!(super::save_before_close(&answer), save);
    }
}
#[test]
fn a_failed_startup_health_check_still_exits() {
    let mut app = CleanSlateApp::default();
    assert_eq!(app.update(Message::UpdateHealthChecked(Ok(()))).units(), 0);
    let failed = app.update(Message::UpdateHealthChecked(Err("tampered".into())));
    assert!(failed.units() > 0);
    assert_eq!(app.messages.last().unwrap(), "tampered");
}
