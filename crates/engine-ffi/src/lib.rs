//! C functions over `rust_app::app::engine` for the Blood interface.
//! One engine, used from the window's thread only.
use rust_app::app::engine::{Engine, Missing};
use rust_app::support::RecoveryPrompt;
use rust_app::support::crash_tag;
use rust_app::support::error_reports::{self, ErrorReportSetting};
use rust_app::support::report::{self, ReportForm};
use std::cell::RefCell;
use std::sync::mpsc;

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static REPORT: RefCell<ReportState> = RefCell::new(ReportState::default());
    static RECOVERY: RefCell<RecoveryState> = RefCell::new(RecoveryState::default());
    static ERROR_REPORT_STATUS: RefCell<Option<String>> = const { RefCell::new(None) };
    static ERROR_REPORT_SENDING: RefCell<Option<mpsc::Receiver<(i32, String)>>> =
        const { RefCell::new(None) };
}

fn poll_error_report() {
    let received = ERROR_REPORT_SENDING.with_borrow(|slot| {
        slot.as_ref()
            .and_then(|receiver| match receiver.try_recv() {
                Ok(outcome) => Some(Some(outcome)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
            })
    });
    let Some(outcome) = received else { return };
    ERROR_REPORT_SENDING.with_borrow_mut(|slot| *slot = None);
    let message = match outcome {
        Some((_, message)) => message,
        None => "Sending the crash report stopped unexpectedly.".to_owned(),
    };
    set_error_report_status(Some(message));
}

#[derive(Default)]
struct RecoveryState {
    prompt: Option<RecoveryPrompt>,
}

fn with_recovery<T>(otherwise: T, work: impl FnOnce(&mut RecoveryState) -> T) -> T {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        RECOVERY.with_borrow_mut(work)
    }));
    outcome.unwrap_or(otherwise)
}

enum SaveOutcome {
    Saved(String),
    Cancelled,
    Failed(String),
}

#[derive(Default)]
struct ReportState {
    form: ReportForm,
    status: String,
    saving: Option<mpsc::Receiver<SaveOutcome>>,
    bundle: Option<rust_app::support::DiagnosticBundle>,
}

fn with_report<T>(otherwise: T, work: impl FnOnce(&mut ReportState) -> T) -> T {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        REPORT.with_borrow_mut(work)
    }));
    outcome.unwrap_or(otherwise)
}

fn poll_report() {
    REPORT.with_borrow_mut(|state| {
        let received = state
            .saving
            .as_ref()
            .and_then(|receiver| match receiver.try_recv() {
                Ok(outcome) => Some(Some(outcome)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
            });
        let Some(outcome) = received else { return };
        state.saving = None;
        state.status = match outcome {
            Some(SaveOutcome::Saved(path)) => format!("Diagnostic bundle saved to {path}."),
            Some(SaveOutcome::Failed(error)) => format!("Could not save the bundle: {error}"),
            Some(SaveOutcome::Cancelled) => "Save bundle cancelled.".into(),
            None => "The save dialog closed unexpectedly.".into(),
        };
    });
}

/// Run `work` on the open engine. A panic must not cross into the caller.
fn with<T>(otherwise: T, work: impl FnOnce(&mut Engine) -> T) -> T {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ENGINE.with_borrow_mut(|engine| engine.as_mut().map(work))
    }));
    outcome.ok().flatten().unwrap_or(otherwise)
}

/// # Safety
/// `data` must point to `len` readable values, or `len` must be 0.
unsafe fn input<'a, T>(data: *const T, len: usize) -> &'a [T] {
    if data.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts(data, len) }
    }
}

/// # Safety
/// `data` must point to `len` writable values nobody else uses, or `len` must be 0.
unsafe fn output<'a, T>(data: *mut T, len: usize) -> &'a mut [T] {
    if data.is_null() || len == 0 {
        &mut []
    } else {
        // SAFETY: promised by the caller.
        unsafe { std::slice::from_raw_parts_mut(data, len) }
    }
}

/// Open a project, or start with nothing open when `len` is 0.
///
/// # Safety
/// See [`input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_open(path: *const u8, len: usize) -> i32 {
    rust_app::support::install();
    // SAFETY: same contract.
    let Ok(path) = std::str::from_utf8(unsafe { input(path, len) }) else {
        rust_app::support::record_fatal("startup", "The project path was not valid text.");
        return 0;
    };
    let path = (!path.is_empty()).then(|| path.into());
    let opened = std::panic::catch_unwind(|| Engine::open(path));
    let Ok(engine) = opened else { return 0 };
    ENGINE.with_borrow_mut(|slot| *slot = Some(engine));
    ERROR_REPORT_STATUS.with_borrow_mut(|status| *status = None);
    let prompt = std::panic::catch_unwind(rust_app::support::begin_run).unwrap_or(None);
    RECOVERY.with_borrow_mut(|state| state.prompt = prompt);
    1
}

/// 1 when the next-launch crash recovery prompt or a queued error report is waiting to be shown.
#[unsafe(no_mangle)]
pub extern "C" fn cs_recovery_prompt() -> i32 {
    with_recovery(0, |state| {
        i32::from(state.prompt.is_some() || error_reports::current_has_pending())
    })
}

fn queued_recovery_actual() -> String {
    let mut text = "A crash report is ready to review before sending.".to_owned();
    if let Some(signature) = error_reports::current_queued_signature() {
        text.push_str("\nCrash signature: ");
        text.push_str(&crash_tag(&signature));
    }
    text
}

/// UTF-8 recovery text. `what`: 0 prompt question, 1 prefilled report "Actual behavior".
/// Returns the total byte length and writes as much as fits in `out`.
///
/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_recovery_text(what: i32, out: *mut u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, len) };
    let text = with_recovery(String::new(), |state| match state.prompt.as_ref() {
        Some(prompt) => match what {
            0 => prompt.message.to_owned(),
            1 => prompt.actual.clone(),
            _ => String::new(),
        },
        None => match what {
            0 if error_reports::current_has_pending() => {
                "A crash report is ready to review before sending.".to_owned()
            }
            1 if error_reports::current_has_pending() => queued_recovery_actual(),
            _ => String::new(),
        },
    });
    let fits = text.floor_char_boundary(out.len());
    out[..fits].copy_from_slice(&text.as_bytes()[..fits]);
    text.len() as i32
}

/// Answer the recovery prompt. 0 opens the report flow preloaded with the crash and clears the
/// prompt (returns 1), or opens the queued error-report review when only a queued report was
/// waiting (returns 2); 1 dismisses it (returns 0). Dismissal is already saved for the same
/// crash signature/version.
#[unsafe(no_mangle)]
pub extern "C" fn cs_recovery_act(what: i32) -> i32 {
    with_recovery(0, |state| {
        if let Some(prompt) = state.prompt.take() {
            if what != 0 {
                return 0;
            }
            let stage = prompt.report_stage();
            let actual = prompt.actual;
            REPORT.with_borrow_mut(|report| {
                *report = ReportState::default();
                report.form.actual = actual;
                report.form.stage = stage;
            });
            return 1;
        }
        if what != 0 || !error_reports::current_has_pending() {
            return 0;
        }
        2
    })
}

/// Collect background work and return the stage (`Stage` as a number).
#[unsafe(no_mangle)]
pub extern "C" fn cs_tick() -> i32 {
    poll_report();
    poll_error_report();
    with(5, |engine| {
        engine.tick();
        engine.stage() as i32
    })
}

/// Numbers: 0 tracks, 1 duration, 2 position, 3 playing, 4 silencing, 5 examples,
/// 6 the track still to mark by hand (-1 none, -2 a moment when nobody talks), 7 export percent,
/// 8 whether an earlier recording can be continued, 9 to 13 the sound settings (attenuation in dB;
/// full volume before speech, fade up, fade down and ignored gap in ms), 14 soloed tracks as bits,
/// 15 whether a sound change can be undone, 16 whether an example change can, 17 whether tracks are
/// matched in loudness, 100 and up how many dB matching changes each track.
#[unsafe(no_mangle)]
pub extern "C" fn cs_number(what: i32) -> f64 {
    with(0.0, |engine| match what {
        0 => engine.tracks() as f64,
        1 => engine.duration(),
        2 => engine.position(),
        3 => f64::from(u8::from(engine.is_playing())),
        4 => f64::from(u8::from(engine.is_silencing())),
        5 => engine.examples().len() as f64,
        6 => match engine.missing() {
            Some(Missing::Track(track)) => track as f64,
            Some(Missing::Quiet) => -2.0,
            None => -1.0,
        },
        7 => f64::from(engine.export_progress()),
        8 => f64::from(u8::from(engine.can_continue())),
        9..=13 => f64::from(engine.sound(what as usize - 9)),
        14 => {
            let soloed = (0..32).filter(|&track| engine.is_soloed(track));
            f64::from(soloed.fold(0u32, |bits, track| bits | 1 << track))
        }
        15 => f64::from(u8::from(engine.can_undo_sound())),
        16 => f64::from(u8::from(engine.can_undo())),
        17 => f64::from(u8::from(engine.is_matching_levels())),
        100.. => f64::from(engine.level_change(what as usize - 100)),
        _ => 0.0,
    })
}

/// UTF-8 text: -1 status, -2 last action, -3 export error, nonnegative track name.
///
/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_text(what: i32, out: *mut u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, len) };
    with(0, |engine| {
        let text = match what {
            -3 => engine.export_error().to_owned(),
            -2 => engine.action_message().to_owned(),
            -1 => engine.status(),
            track => engine.track_name(track as usize),
        };
        let fits = text.floor_char_boundary(out.len());
        out[..fits].copy_from_slice(&text.as_bytes()[..fits]);
        fits as i32
    })
}

/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_levels(t: i32, start: f64, end: f64, out: *mut f32, n: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, n) };
    with(0, |engine| {
        i32::from(engine.levels(t as usize, start, end, out))
    })
}

/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_gains(t: i32, start: f64, end: f64, out: *mut f32, n: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, n) };
    with(0, |engine| {
        i32::from(engine.gains(t as usize, start, end, out))
    })
}

/// 0 stop, 1 play, 2 seek (seconds), 3 hear (0 original, 1 cleaned, 2 removed), 4 save the turned
/// sound settings, 5 accept, 6 undo an example change,
/// 7 choose tracks, 8 choose a project, 9 continue the last one, 10 export, 11 show the export,
/// 13 to 17 turn a sound setting (see `cs_number`), 18 silencing on or off,
/// 19 reset the sound, 20 undo a sound change, 21 solo a track on or off, 22 remove an example (id),
/// 23 match the loudness of the tracks or not, 24 redo an example change,
/// 25 cancel export, 26 dismiss the export result.
#[unsafe(no_mangle)]
pub extern "C" fn cs_do(what: i32, value: f64) {
    with((), |engine| match what {
        0 => engine.play(false),
        1 => engine.play(true),
        2 => engine.seek(value),
        3 => engine.hear(value as u8),
        4 => engine.settle_sound(),
        5 => engine.accept_draft(),
        6 => engine.undo(),
        7 => engine.choose_tracks(),
        8 => engine.choose_project(),
        9 => engine.continue_last(),
        10 => engine.export(),
        11 => engine.show_export(),
        13..=17 => engine.turn_sound(what as usize - 13, value as f32),
        18 => engine.toggle_silencing(),
        19 => engine.reset_sound(),
        20 => engine.undo_sound(),
        21 => engine.toggle_solo(value as usize),
        22 => engine.remove_example(value as i64),
        23 => engine.toggle_level_match(),
        24 => engine.redo(),
        25 => engine.cancel_export(),
        26 => engine.dismiss_export(),
        _ => {}
    });
}

/// Write an example as id, start, end, people talking (bits) and origin (`Origin` as a number).
/// Returns 0 when there is no such example.
///
/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_example(index: i32, out: *mut f64, len: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, len) };
    with(0, |engine| {
        let examples = engine.examples();
        let (Some(example), [id, start, end, talking, origin]) =
            (examples.get(index as usize), out)
        else {
            return 0;
        };
        *id = example.id as f64;
        *start = example.start;
        *end = example.end;
        *talking = f64::from(example.talking);
        *origin = f64::from(example.origin as u8);
        1
    })
}

/// `tracks` has one bit for each person talking; 0 is nobody. `changed` is the id of the example
/// this corrects, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn cs_say(start: f64, end: f64, tracks: u32, changed: f64) -> i32 {
    with(0, |engine| {
        let talking: Vec<usize> = (0..32).filter(|bit| tracks >> bit & 1 == 1).collect();
        i32::from(engine.say_who_talks(
            start,
            end,
            &talking,
            (changed != 0.0).then_some(changed as i64),
        ))
    })
}

/// Check the shipped files with made-up sound and write the outcome to `report`, unless `len` is 0.
/// Returns 1 when everything works.
///
/// # Safety
/// See [`input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_self_check(report: *const u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let Ok(report) = std::str::from_utf8(unsafe { input(report, len) }) else {
        return 0;
    };
    let report = (!report.is_empty()).then(|| std::path::Path::new(report));
    std::panic::catch_unwind(|| i32::from(rust_app::report_package_self_check(report))).unwrap_or(0)
}

/// Set one free-text report field: 0 steps, 1 expected, 2 actual. Kept in memory only.
///
/// # Safety
/// See [`input`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_report_set(field: i32, data: *const u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let Ok(text) = std::str::from_utf8(unsafe { input(data, len) }) else {
        return -1;
    };
    with_report(-1, |state| {
        match field {
            0 => state.form.steps = text.to_owned(),
            1 => state.form.expected = text.to_owned(),
            2 => state.form.actual = text.to_owned(),
            _ => return -1,
        }
        0
    })
}

/// Choose the stage index matching the issue form. Returns the stored index, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn cs_report_set_stage(stage: i32) -> i32 {
    with_report(-1, |state| {
        let Ok(index) = usize::try_from(stage) else {
            return -1;
        };
        if index >= report::REPORT_STAGES.len() {
            return -1;
        }
        state.form.stage = index;
        index as i32
    })
}

/// Missing required fields as bits: 1 steps, 2 expected, 4 actual.
#[unsafe(no_mangle)]
pub extern "C" fn cs_report_missing() -> i32 {
    with_report(-1, |state| state.form.missing_mask() as i32)
}

/// UTF-8 report text. `what`: 0 preview/copied report text, 1 last action status, 2 issue URL.
/// Returns the total byte length and writes as much as fits in `out`.
///
/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_report_text(what: i32, out: *mut u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, len) };
    with_report(0, |state| {
        let text = match what {
            0 => {
                if state.bundle.is_none() {
                    state.bundle = Some(report::current_bundle());
                }
                let bundle = state.bundle.as_ref().expect("bundle was just built");
                report::report_text(&state.form, bundle)
            }
            1 => state.status.clone(),
            2 => {
                if state.bundle.is_none() {
                    state.bundle = Some(report::current_bundle());
                }
                let bundle = state.bundle.as_ref().expect("bundle was just built");
                report::issue_link(&state.form, bundle).url
            }
            _ => String::new(),
        };
        let fits = text.floor_char_boundary(out.len());
        out[..fits].copy_from_slice(&text.as_bytes()[..fits]);
        text.len() as i32
    })
}

/// Report actions. 0 open GitHub issue, 1 save bundle (dialog), 2 copy report to clipboard,
/// 3 refresh the cached diagnostic bundle snapshot when the form opens.
/// Returns 1 opened, 2 fields missing, 3 opened with clipboard fallback, 4 opened but clipboard
/// failed, 0 failed, 10 save dialog started, 11 copied, 12 clipboard failed.
#[unsafe(no_mangle)]
pub extern "C" fn cs_report_act(what: i32) -> i32 {
    poll_report();
    with_report(0, |state| match what {
        0 => open_report_issue(state),
        1 => start_save_bundle(state),
        2 => copy_report(state),
        3 => {
            state.bundle = Some(report::current_bundle());
            1
        }
        _ => 0,
    })
}

fn open_report_issue(state: &mut ReportState) -> i32 {
    if state.form.missing_mask() != 0 {
        state.status = "Fill in steps to reproduce, expected behavior and actual behavior.".into();
        return 2;
    }
    if state.bundle.is_none() {
        state.bundle = Some(report::current_bundle());
    }
    let bundle = state.bundle.as_ref().expect("bundle was just built");
    let text = report::report_text(&state.form, bundle);
    let link = report::issue_link(&state.form, bundle);
    let mut copied = false;
    let mut copy_failed = false;
    if link.too_long {
        match report::copy_to_clipboard(&text) {
            Ok(()) => copied = true,
            Err(_) => copy_failed = true,
        }
    }
    match report::open_url(&link.url) {
        Ok(()) => {
            if link.too_long {
                if copied {
                    state.status = "The report was too long for the link, so its text was copied \
                        to the clipboard. Paste it into the GitHub form and review it before \
                        submitting."
                        .into();
                    return 3;
                }
                if copy_failed {
                    state.status = format!(
                        "Opened the GitHub form, but copying the too-long report to the clipboard \
                         failed. Copy the report text from the preview manually. Form: {}",
                        link.url
                    );
                    return 4;
                }
            }
            state.status =
                "Opened the GitHub issue form in your browser. Review it there; nothing \
                is posted until you submit."
                    .into();
            1
        }
        Err(error) => {
            let mut message = format!("Could not open the browser: {error} ");
            if link.too_long {
                if copied {
                    message.push_str("The report text was copied to the clipboard. ");
                } else if copy_failed {
                    message.push_str(
                        "Copying the report text to the clipboard failed; copy it from the preview \
                         manually. ",
                    );
                }
            }
            if report::copy_to_clipboard(&link.url).is_ok() {
                message.push_str(
                    "The issue link was copied to the clipboard; paste it into a browser to open \
                     the form. Nothing has been sent.",
                );
            } else {
                message.push_str(&format!("Copy this link into a browser: {}", link.url));
            }
            state.status = message;
            0
        }
    }
}

fn start_save_bundle(state: &mut ReportState) -> i32 {
    if state.saving.is_some() {
        state.status = "The save dialog is already open.".into();
        return 0;
    }
    if state.bundle.is_none() {
        state.bundle = Some(report::current_bundle());
    }
    let bundle = state.bundle.clone().expect("bundle was just built");
    let (sender, receiver) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("cleanslate-report-save".into())
        .spawn(move || {
            let outcome = match rfd::FileDialog::new()
                .add_filter("Zip archive", &["zip"])
                .set_file_name(report::default_bundle_file_name())
                .save_file()
            {
                Some(path) => match report::save_bundle_at(&bundle, &path) {
                    Ok(()) => SaveOutcome::Saved(path.display().to_string()),
                    Err(error) => SaveOutcome::Failed(error),
                },
                None => SaveOutcome::Cancelled,
            };
            let _ = sender.send(outcome);
        });
    match started {
        Ok(_) => {
            state.saving = Some(receiver);
            state.status = "Choose where to save the diagnostic bundle.".into();
            10
        }
        Err(error) => {
            state.status = format!("Could not open the save dialog: {error}");
            0
        }
    }
}

fn copy_report(state: &mut ReportState) -> i32 {
    if state.bundle.is_none() {
        state.bundle = Some(report::current_bundle());
    }
    let bundle = state.bundle.as_ref().expect("bundle was just built");
    let text = report::report_text(&state.form, bundle);
    match report::copy_to_clipboard(&text) {
        Ok(()) => {
            state.status = "Copied the report text and diagnostic bundle preview to the \
                clipboard. Nothing has been sent."
                .into();
            11
        }
        Err(error) => {
            state.status = format!(
                "Could not copy to the clipboard ({error}). Copy the report text from the preview \
                 manually, or save the bundle and attach it to the issue yourself."
            );
            12
        }
    }
}

#[cfg(test)]
fn save_report_bundle(path: &std::path::Path) -> Result<(), String> {
    let bundle = report::current_bundle();
    report::save_bundle_at(&bundle, path)
}

fn set_error_report_status(message: Option<String>) {
    ERROR_REPORT_STATUS.with_borrow_mut(|status| *status = message);
}

fn error_report_status_text() -> String {
    ERROR_REPORT_STATUS
        .with_borrow(|status| status.clone())
        .unwrap_or_else(error_reports::current_status_text)
}

/// Error report numbers: 0 effective setting (0 off, 1 ask me, 2 automatic), 1 forced off by
/// an environment setting, 2 receiver endpoint configured, 3 queued report count.
#[unsafe(no_mangle)]
pub extern "C" fn cs_error_report_number(what: i32) -> i32 {
    std::panic::catch_unwind(|| match what {
        0 => error_reports::current_effective().code(),
        1 => i32::from(error_reports::current_forced_off()),
        2 => i32::from(error_reports::current_endpoint_configured()),
        3 => error_reports::current_queued_count(),
        _ => 0,
    })
    .unwrap_or(0)
}

/// Set the Automatic error reports mode: 0 Off, 1 Ask me, 2 Automatic. Returns the effective
/// mode, or -1 when rejected.
#[unsafe(no_mangle)]
pub extern "C" fn cs_error_report_set(mode: i32) -> i32 {
    std::panic::catch_unwind(|| {
        let Some(setting) = ErrorReportSetting::from_code(mode) else {
            set_error_report_status(Some("Unknown error report setting.".into()));
            return -1;
        };
        match error_reports::current_set_setting(setting) {
            Ok(effective) => {
                set_error_report_status(None);
                effective.code()
            }
            Err(error) => {
                set_error_report_status(Some(error));
                -1
            }
        }
    })
    .unwrap_or(-1)
}

/// UTF-8 error report text. `what`: 0 exact payload preview, 1 setting status or last action.
/// Returns the total byte length and writes as much as fits in `out`.
///
/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_error_report_text(what: i32, out: *mut u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, len) };
    let text = std::panic::catch_unwind(|| match what {
        0 => error_reports::current_payload_preview(),
        1 => error_report_status_text(),
        _ => String::new(),
    })
    .unwrap_or_default();
    let fits = text.floor_char_boundary(out.len());
    out[..fits].copy_from_slice(&text.as_bytes()[..fits]);
    text.len() as i32
}

/// Error report actions. 0 approve and send the next queued report, 1 discard queued reports.
/// Returns 1 sent, 2 no endpoint configured, 3 delivery failed, 4 discarded, 10 sending started,
/// 0 nothing to do.
#[unsafe(no_mangle)]
pub extern "C" fn cs_error_report_act(what: i32) -> i32 {
    std::panic::catch_unwind(|| match what {
        0 => {
            if !error_reports::current_endpoint_configured() {
                let (code, message) = error_reports::current_approve_next();
                set_error_report_status(Some(message));
                return code;
            }
            if ERROR_REPORT_SENDING.with_borrow(|slot| slot.is_some()) {
                return 10;
            }
            let (sender, receiver) = mpsc::channel();
            let started = std::thread::Builder::new()
                .name("cleanslate-error-report".into())
                .spawn(move || {
                    let outcome = std::panic::catch_unwind(error_reports::current_approve_next)
                        .unwrap_or_else(|_| {
                            (0, "Sending the crash report stopped unexpectedly.".into())
                        });
                    let _ = sender.send(outcome);
                });
            if started.is_err() {
                set_error_report_status(Some("Could not start sending the crash report.".into()));
                return 3;
            }
            ERROR_REPORT_SENDING.with_borrow_mut(|slot| *slot = Some(receiver));
            set_error_report_status(Some("Sending the crash report…".into()));
            10
        }
        1 => {
            if error_reports::current_discard_queue() {
                set_error_report_status(Some("Discarded queued error reports.".into()));
                4
            } else {
                set_error_report_status(Some("No queued error reports.".into()));
                0
            }
        }
        _ => 0,
    })
    .unwrap_or(0)
}

/// Run the diagnostics command line (`--diagnostic-bundle <path>`) from the packaged window.
/// Returns the command exit code, or -1 when this process was not started with that command.
#[unsafe(no_mangle)]
pub extern "C" fn cs_support_cli() -> i32 {
    rust_app::support::install();
    rust_app::support::cli().unwrap_or(-1)
}

/// Reset the window only when the engine has saved and closed the previous recording.
#[unsafe(no_mangle)]
pub extern "C" fn cs_start_over() -> i32 {
    with(0, |engine| i32::from(engine.start_over()))
}

/// Finish saving before the program ends. Returns 0 when the latest changes were not saved.
#[unsafe(no_mangle)]
pub extern "C" fn cs_close() -> i32 {
    let closed = with(0, |engine| i32::from(engine.close()));
    if closed == 1 {
        rust_app::support::finish_clean();
    }
    closed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn set_field(field: i32, text: &str) {
        // SAFETY: the pointer and length describe a live UTF-8 buffer.
        let code = unsafe { cs_report_set(field, text.as_ptr(), text.len()) };
        assert_eq!(code, 0);
    }

    fn report_text(what: i32) -> String {
        // SAFETY: a null buffer with length 0 asks for the required size.
        let needed = unsafe { cs_report_text(what, std::ptr::null_mut(), 0) };
        assert!(needed > 0, "expected text for {what}");
        let mut buffer = vec![0u8; needed as usize];
        // SAFETY: the buffer is writable and has the reported length.
        let written = unsafe { cs_report_text(what, buffer.as_mut_ptr(), buffer.len()) };
        assert_eq!(written, needed);
        String::from_utf8(buffer).unwrap()
    }

    fn recovery_text(what: i32) -> String {
        // SAFETY: a null buffer with length 0 asks for the required size.
        let needed = unsafe { cs_recovery_text(what, std::ptr::null_mut(), 0) };
        if needed <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u8; needed as usize];
        // SAFETY: the buffer is writable and has the reported length.
        let written = unsafe { cs_recovery_text(what, buffer.as_mut_ptr(), buffer.len()) };
        assert_eq!(written, needed);
        String::from_utf8(buffer).unwrap()
    }

    fn error_report_text(what: i32) -> String {
        // SAFETY: a null buffer with length 0 asks for the required size.
        let needed = unsafe { cs_error_report_text(what, std::ptr::null_mut(), 0) };
        if needed <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u8; needed as usize];
        // SAFETY: the buffer is writable and has the reported length.
        let written = unsafe { cs_error_report_text(what, buffer.as_mut_ptr(), buffer.len()) };
        assert_eq!(written, needed);
        String::from_utf8(buffer).unwrap()
    }

    #[test]
    fn report_ffi_keeps_text_in_memory_and_validates() {
        let dir = std::env::temp_dir().join(format!(
            "cleanslate-ffi-report-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        rust_app::support::install_in(&dir);
        REPORT.with_borrow_mut(|state| *state = ReportState::default());

        assert_eq!(cs_report_missing(), 7);
        assert_eq!(cs_report_act(0), 2);
        assert!(report_text(1).contains("Fill in"));

        set_field(0, "Private steps marker");
        set_field(1, "Private expected marker");
        set_field(2, "Private actual marker");
        assert_eq!(cs_report_missing(), 0);
        assert_eq!(cs_report_set_stage(7), 7);
        assert_eq!(cs_report_set_stage(99), -1);

        let preview = report_text(0);
        assert!(preview.contains("Private steps marker"));
        assert!(preview.contains("manifest.json"));
        let url = report_text(2);
        assert!(url.contains("template=bug-report.yml"));
        assert!(url.contains("stage=Diagnostics%2C%20crash%20report%20or%20bundle"));

        let log = fs::read_to_string(dir.join("clean.log")).unwrap_or_default();
        assert!(!log.contains("Private steps marker"));
        assert!(!log.contains("Private expected marker"));

        let zip_path = dir.join("bundle.zip");
        save_report_bundle(&zip_path).unwrap();
        assert!(fs::metadata(&zip_path).unwrap().len() > 0);
        assert!(save_report_bundle(&zip_path).is_err());

        // Recovery prompt FFI: preloads the report with the crash text and clears the prompt.
        assert_eq!(cs_recovery_prompt(), 0);
        RECOVERY.with_borrow_mut(|state| {
            state.prompt = Some(RecoveryPrompt {
                message: rust_app::support::PROMPT_MESSAGE,
                signature: Some("a".repeat(64)),
                actual: "CleanSlate closed unexpectedly last time.\nCrash signature: [crash:aaa]"
                    .into(),
            })
        });
        assert_eq!(cs_recovery_prompt(), 1);
        assert!(recovery_text(0).contains("closed unexpectedly"));
        assert!(recovery_text(1).contains("[crash:aaa]"));
        assert_eq!(cs_recovery_act(0), 1);
        assert_eq!(cs_recovery_prompt(), 0);
        assert_eq!(cs_report_missing(), 3, "steps and expected are still empty");
        assert_eq!(cs_report_set_stage(8), 8);
        assert!(report_text(0).contains("CleanSlate closed unexpectedly last time."));

        // Error report setting defaults to Off, persists, drops the queue on Off, and previews
        // only the allowed payload fields.
        assert_eq!(cs_error_report_number(0), 0);
        assert_eq!(cs_error_report_number(3), 0);
        assert_eq!(cs_error_report_set(1), 1);
        assert_eq!(cs_error_report_number(0), 1);
        rust_app::support::record_fatal(
            "startup",
            r"private panic message C:\Users\AliceW\Music\The Secret Show\episode 42.wav",
        )
        .unwrap();
        assert_eq!(cs_error_report_number(3), 1);
        let preview = error_report_text(0);
        for field in [
            "\"error_class\"",
            "\"signature\"",
            "\"app_frames\"",
            "\"app_version\"",
            "\"os\"",
            "\"arch\"",
        ] {
            assert!(preview.contains(field), "missing {field} in {preview}");
        }
        for forbidden in [
            "\"message\"",
            "\"backtrace\"",
            "\"location\"",
            "AliceW",
            "Secret Show",
            "episode 42",
            "private panic message",
            "Private steps marker",
        ] {
            assert!(
                !preview.contains(forbidden),
                "{forbidden} leaked: {preview}"
            );
        }
        assert!(!error_report_text(1).is_empty());
        assert_eq!(
            cs_error_report_act(0),
            2,
            "unconfigured send is not attempted"
        );
        assert_eq!(cs_error_report_number(3), 1);
        assert_eq!(cs_error_report_set(2), 2);
        assert_eq!(cs_error_report_number(0), 2);
        assert_eq!(cs_error_report_number(2), 0);
        assert!(error_report_text(1).contains("behaves like Ask me"));
        assert_eq!(cs_recovery_prompt(), 1);
        assert!(recovery_text(0).contains("ready to review"));
        assert_eq!(
            cs_recovery_act(0),
            2,
            "queued report opens the review screen"
        );
        assert_eq!(
            cs_recovery_prompt(),
            1,
            "queued report stays queued until approved or discarded"
        );
        assert_eq!(cs_error_report_set(0), 0);
        assert_eq!(cs_error_report_number(3), 0, "Off drops the queue");
        assert_eq!(cs_recovery_prompt(), 0);
        assert_eq!(cs_error_report_set(99), -1);
        assert_eq!(cs_error_report_act(1), 0);

        let _ = fs::remove_dir_all(&dir);
    }
}
