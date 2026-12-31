use rust_app::support::{
    Diagnostics,
    error_reports::{
        DO_NOT_TRACK_ENV, ErrorReportSetting, SETTING_ENV, effective_setting, forced_off, queued,
        set_setting,
    },
};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn temp_dir(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "cleanslate-support-error-reports-{name}-{}-{nonce}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn env_overrides_force_off_and_drop_a_saved_queue() {
    let dir = temp_dir("env");
    let diagnostics = Diagnostics::open(&dir).unwrap();
    set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap();
    diagnostics
        .record_fatal(
            "startup",
            r"private C:\Users\AliceW\Music\The Secret Show\episode 42.wav",
        )
        .unwrap();
    assert_eq!(queued(&diagnostics).len(), 1);
    drop(diagnostics);

    let previous_setting = std::env::var(SETTING_ENV).ok();
    let previous_track = std::env::var(DO_NOT_TRACK_ENV).ok();
    // SAFETY: this integration test binary contains one test, so no other test reads the
    // environment while the override is set; both variables are restored before returning.
    unsafe {
        std::env::set_var(SETTING_ENV, "off");
        std::env::remove_var(DO_NOT_TRACK_ENV);
    }
    assert!(forced_off());
    let forced = Diagnostics::open(&dir).unwrap();
    assert_eq!(effective_setting(&forced), ErrorReportSetting::Off);
    assert!(
        queued(&forced).is_empty(),
        "environment override drops queue"
    );
    assert!(set_setting(&forced, ErrorReportSetting::AskMe).is_err());
    forced.record_fatal("startup", "another failure").unwrap();
    assert!(queued(&forced).is_empty(), "off collects nothing");
    drop(forced);

    // Remove the first override, queue again, then force Off with DO_NOT_TRACK=1.
    // SAFETY: same single-test process.
    unsafe {
        std::env::remove_var(SETTING_ENV);
        std::env::remove_var(DO_NOT_TRACK_ENV);
    }
    let restored = Diagnostics::open(&dir).unwrap();
    set_setting(&restored, ErrorReportSetting::AskMe).unwrap();
    restored
        .record_fatal("startup", "queued before track")
        .unwrap();
    assert_eq!(queued(&restored).len(), 1);
    drop(restored);
    // SAFETY: same single-test process.
    unsafe {
        std::env::set_var(DO_NOT_TRACK_ENV, "1");
    }
    assert!(forced_off());
    let tracked = Diagnostics::open(&dir).unwrap();
    assert_eq!(effective_setting(&tracked), ErrorReportSetting::Off);
    assert!(queued(&tracked).is_empty());
    drop(tracked);

    // SAFETY: restore both variables for any later test in this binary.
    unsafe {
        match previous_setting {
            Some(value) => std::env::set_var(SETTING_ENV, value),
            None => std::env::remove_var(SETTING_ENV),
        }
        match previous_track {
            Some(value) => std::env::set_var(DO_NOT_TRACK_ENV, value),
            None => std::env::remove_var(DO_NOT_TRACK_ENV),
        }
    }
    let _ = fs::remove_dir_all(&dir);
}
