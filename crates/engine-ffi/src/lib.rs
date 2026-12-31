//! C functions over `rust_app::app::engine` for the Blood interface.
//! One engine, used from the window's thread only.
use rust_app::app::engine::{Engine, Missing};
use std::cell::RefCell;

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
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
        return 0;
    };
    let path = (!path.is_empty()).then(|| path.into());
    let opened = std::panic::catch_unwind(|| Engine::open(path));
    let Ok(engine) = opened else { return 0 };
    ENGINE.with_borrow_mut(|slot| *slot = Some(engine));
    1
}

/// Collect background work and return the stage (`Stage` as a number).
#[unsafe(no_mangle)]
pub extern "C" fn cs_tick() -> i32 {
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

/// Reset the window only when the engine has saved and closed the previous recording.
#[unsafe(no_mangle)]
pub extern "C" fn cs_start_over() -> i32 {
    with(0, |engine| i32::from(engine.start_over()))
}

/// Finish saving before the program ends. Returns 0 when the latest changes were not saved.
#[unsafe(no_mangle)]
pub extern "C" fn cs_close() -> i32 {
    with(1, |engine| i32::from(engine.close()))
}
