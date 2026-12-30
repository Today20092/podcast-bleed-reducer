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

/// Numbers: 0 tracks, 1 duration, 2 position, 3 playing, 4 attenuation in dB, 5 marks,
/// 6 the track still to mark by hand (-1 none, -2 a moment when nobody talks), 7 export percent,
/// 8 whether an earlier recording can be continued.
#[unsafe(no_mangle)]
pub extern "C" fn cs_number(what: i32) -> f64 {
    with(0.0, |engine| match what {
        0 => engine.tracks() as f64,
        1 => engine.duration(),
        2 => engine.position(),
        3 => f64::from(u8::from(engine.is_playing())),
        4 => f64::from(engine.attenuation()),
        5 => engine.marks() as f64,
        6 => match engine.missing() {
            Some(Missing::Track(track)) => track as f64,
            Some(Missing::Quiet) => -2.0,
            None => -1.0,
        },
        7 => f64::from(engine.export_progress()),
        8 => f64::from(u8::from(engine.can_continue())),
        _ => 0.0,
    })
}

/// UTF-8 text: -1 is the status, others a track name. Returns the length written.
///
/// # Safety
/// See [`output`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cs_text(what: i32, out: *mut u8, len: usize) -> i32 {
    // SAFETY: same contract.
    let out = unsafe { output(out, len) };
    with(0, |engine| {
        let text = usize::try_from(what).map_or_else(|_| engine.status(), |t| engine.track_name(t));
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

/// 0 stop, 1 play, 2 seek (seconds), 3 hear cleaned (0 or 1), 4 attenuation (dB), 5 accept, 6 undo,
/// 7 choose tracks, 8 choose a project, 9 continue the last one, 10 export, 11 show the export,
/// 12 start over.
#[unsafe(no_mangle)]
pub extern "C" fn cs_do(what: i32, value: f64) {
    with((), |engine| match what {
        0 => engine.play(false),
        1 => engine.play(true),
        2 => engine.seek(value),
        3 => engine.hear_cleaned(value != 0.0),
        4 => engine.set_attenuation(value as f32),
        5 => engine.accept_draft(),
        6 => engine.undo(),
        7 => engine.choose_tracks(),
        8 => engine.choose_project(),
        9 => engine.continue_last(),
        10 => engine.export(),
        11 => engine.show_export(),
        12 => engine.start_over(),
        _ => {}
    });
}

/// `tracks` has one bit for each person talking; 0 is nobody.
#[unsafe(no_mangle)]
pub extern "C" fn cs_say(start: f64, end: f64, tracks: u32) -> i32 {
    with(0, |engine| {
        let talking: Vec<usize> = (0..32).filter(|bit| tracks >> bit & 1 == 1).collect();
        i32::from(engine.say_who_talks(start, end, &talking))
    })
}

/// Finish saving before the program ends. Returns 0 when the latest changes were not saved.
#[unsafe(no_mangle)]
pub extern "C" fn cs_close() -> i32 {
    with(1, |engine| i32::from(engine.close()))
}
