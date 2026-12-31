//! Random sequences of what the owner can do in the Blood interface, made and shrunk by Tear.
//! A failure prints the shortest sequence that breaks a rule and a command that replays it.
//! The seed is fixed so CI is repeatable. To search further: `PBT_SEED=7 PBT_MAX_RUNS=2000`.
use super::*;
use crate::analysis_session::AnalysisSession;
use std::path::Path;
use tear_pbt::prelude::*;

/// The fixture lasts four seconds. Times are quarter seconds, the shortest example allowed, so
/// neighbours touch, overlap and run past the end often.
const QUARTERS: u8 = 16;

#[derive(Clone, Debug)]
enum Act {
    /// `who` has one bit per track. `changed` picks an example to correct.
    Say {
        start: u8,
        quarters: u8,
        who: u32,
        changed: Option<u8>,
    },
    Remove(u8),
    Undo,
    Redo,
    Turn(usize, f32),
    Silence,
    MatchLevels,
    ResetSound,
    UndoSound,
    /// Close and open again, with a dial still held if there is one.
    Reopen(Option<(usize, f32)>),
    /// Let background work finish. Without it the next action interrupts that work.
    Wait,
}

fn dial() -> Gen<(usize, f32)> {
    let times = (gens::usize_range(1..=4), gens::u32_range(0..=4));
    gens::one_of([
        gens::u32_range(0..=4).map(|step| (0, step as f32 * -6.0)),
        gens::tuple(times).map(|(setting, step)| (setting, step as f32 * 50.0)),
    ])
}

/// `sound` and `wait` are how often those happen, against the other actions.
fn acts(most: usize, sound: u32, wait: u32) -> Gen<Vec<Act>> {
    let say = gens::tuple((
        gens::u8_range(0..=QUARTERS),
        gens::u8_range(0..=6),
        gens::u32_range(0..=3),
        gens::option(gens::u8_range(0..=7)),
    ));
    let act = gens::frequency([
        (
            6,
            say.map(|(start, quarters, who, changed)| Act::Say {
                start,
                quarters,
                who,
                changed,
            }),
        ),
        (2, gens::u8_range(0..=7).map(Act::Remove)),
        (4, gens::constant(Act::Undo)),
        (3, gens::constant(Act::Redo)),
        (
            3 * sound,
            dial().map(|(setting, value)| Act::Turn(setting, value)),
        ),
        (sound, gens::constant(Act::Silence)),
        (sound, gens::constant(Act::MatchLevels)),
        (sound, gens::constant(Act::ResetSound)),
        (3 * sound, gens::constant(Act::UndoSound)),
        (2, gens::option(dial()).map(Act::Reopen)),
        (wait, gens::constant(Act::Wait)),
    ]);
    gens::vec(act, 0..=most)
}

type Sound = ([f32; 5], bool, bool);

fn sound(engine: &Engine) -> Sound {
    let settings = std::array::from_fn(|setting| engine.sound(setting));
    (settings, engine.is_silencing(), engine.is_matching_levels())
}

/// What was seen after each edit. Undo and redo must show exactly these again.
struct Seen<T>(Vec<T>, usize);

impl<T: PartialEq> Seen<T> {
    fn edit(&mut self, now: T) {
        if now != self.0[self.1] {
            self.0.truncate(self.1 + 1);
            self.0.push(now);
            self.1 += 1;
        }
    }
}

fn open(project: &Path, analysis: AnalysisSession) -> Engine {
    let mut engine = Engine(CleanSlateApp::default(), None);
    engine.0.analysis = analysis;
    engine
        .0
        .begin_source_loading(SourceRequest::Open(project.into()));
    rest(&mut engine);
    engine
}

/// Close, and open what was saved.
fn reopen(mut engine: Engine, analysis: AnalysisSession) -> Engine {
    assert!(engine.close(), "{}", engine.status());
    let saved = engine.0.project.as_ref().unwrap().path().to_owned();
    drop(engine);
    open(&saved, analysis)
}

fn pick(examples: &[Example], pick: u8) -> Option<Example> {
    let index = usize::from(pick).checked_rem(examples.len())?;
    Some(examples[index])
}

/// Say who talks, and check what that promises: it is accepted when the times are usable, it
/// replaces only what contradicts it, and a refusal is explained and changes nothing.
fn say(engine: &mut Engine, start: u8, quarters: u8, who: u32, changed: Option<u8>) {
    let before = engine.examples();
    let changed = changed.and_then(|changed| pick(&before, changed));
    let (from, to) = (f64::from(start) / 4.0, f64::from(start + quarters) / 4.0);
    let tracks: Vec<usize> = (0..2).filter(|track| who >> track & 1 == 1).collect();
    let accepted = engine.say_who_talks(from, to, &tracks, changed.map(|example| example.id));
    let after = engine.examples();
    let usable = quarters > 0 && start + quarters <= QUARTERS;
    assert_eq!(accepted, usable, "{}", engine.status());
    if !accepted {
        assert_eq!(after, before, "a refusal changed the examples");
        assert!(!engine.status().is_empty(), "a refusal was not explained");
        return;
    }
    let said = |example: &Example| (example.start, example.end, example.talking) == (from, to, who);
    assert!(after.iter().any(said), "what was said is missing");
    for old in before {
        let corrected = changed.is_some_and(|example| example.id == old.id);
        let contradicted = old.start < to && from < old.end && old.talking != who;
        if !corrected {
            assert_eq!(after.contains(&old), !contradicted, "{old:?}");
        }
    }
}

/// A project whose copies can be opened and edited, and the original recordings.
fn template() -> (PathBuf, Vec<(PathBuf, Vec<u8>)>) {
    let (root, project, _) = fixture::session();
    let read = |path: PathBuf| (path.clone(), std::fs::read(path).unwrap());
    (root, project.source_paths().into_iter().map(read).collect())
}

fn copy_of(root: &Path) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let copy = root.join(format!("copy-{next}.cleanslate"));
    std::fs::copy(root.join("project.cleanslate"), &copy).unwrap();
    copy
}

#[test]
fn any_order_of_edits_undo_and_reopening_keeps_the_owners_work() {
    let (root, originals) = template();
    let project = root.clone();
    property(acts(14, 1, 3), move |cx, acts| {
        let mut engine = open(&copy_of(&project), AnalysisSession::default());
        let mut examples = Seen(vec![engine.examples()], 0);
        let mut sounds = Seen(vec![sound(&engine)], 0);
        for act in acts {
            match act {
                Act::Say {
                    start,
                    quarters,
                    who,
                    changed,
                } => {
                    say(&mut engine, start, quarters, who, changed);
                    examples.edit(engine.examples());
                }
                Act::Remove(which) => {
                    if let Some(example) = pick(&engine.examples(), which) {
                        engine.remove_example(example.id);
                        assert!(!engine.examples().contains(&example));
                    }
                    examples.edit(engine.examples());
                }
                Act::Undo => {
                    engine.undo();
                    examples.1 = examples.1.saturating_sub(1);
                }
                Act::Redo => {
                    engine.redo();
                    examples.1 = (examples.1 + 1).min(examples.0.len() - 1);
                }
                Act::Turn(setting, value) => {
                    engine.turn_sound(setting, value);
                    let turned = sound(&engine);
                    assert_eq!(turned.0[setting], value);
                    engine.settle_sound();
                    sounds.edit(turned);
                }
                Act::Silence => {
                    engine.toggle_silencing();
                    let (settings, silent, matched) = sounds.0[sounds.1];
                    sounds.edit((settings, !silent, matched));
                }
                Act::MatchLevels => {
                    engine.toggle_level_match();
                    let (settings, silent, matched) = sounds.0[sounds.1];
                    sounds.edit((settings, silent, !matched));
                }
                Act::ResetSound => {
                    engine.reset_sound();
                    let normal = crate::AutomixParameters::default();
                    let settings = SOUND.map(|setting| setting.value(normal));
                    let (_, _, matched) = sounds.0[sounds.1];
                    sounds.edit((settings, false, matched));
                }
                Act::UndoSound => {
                    engine.undo_sound();
                    sounds.1 = sounds.1.saturating_sub(1);
                }
                Act::Reopen(held) => {
                    cx.collect("reopened");
                    if let Some((setting, value)) = held {
                        engine.turn_sound(setting, value);
                        sounds.edit(sound(&engine));
                    }
                    engine = reopen(engine, AnalysisSession::default());
                    // Undo starts again in a new window.
                    examples = Seen(vec![examples.0.swap_remove(examples.1)], 0);
                    sounds = Seen(vec![sounds.0.swap_remove(sounds.1)], 0);
                }
                // Automatic analysis is off here, so there is nothing to wait for.
                Act::Wait => engine.tick(),
            }
            assert_eq!(engine.examples(), examples.0[examples.1]);
            assert_eq!(sound(&engine), sounds.0[sounds.1]);
            assert_eq!(engine.can_undo(), examples.1 > 0);
            assert_eq!(engine.can_undo_sound(), sounds.1 > 0);
        }
        assert!(engine.close(), "{}", engine.status());
    })
    // Tear found this one: Reset took one undo step for each setting.
    .example(vec![
        Act::Turn(1, 0.0),
        Act::Turn(2, 0.0),
        Act::ResetSound,
        Act::UndoSound,
    ])
    .id("owners_work")
    .seed(138)
    .failure_dir("none")
    .check();
    for (path, original) in originals {
        assert!(std::fs::read(path).unwrap() == original);
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// Whether a track has a result, its gains and its level change.
type Track = (bool, Vec<f32>, f32);

/// Everything the Listen screen draws from the analysis.
fn result(engine: &Engine) -> (Stage, Option<Missing>, Vec<Track>) {
    let tracks = (0..engine.tracks()).map(|track| {
        let mut gains = vec![0.0; 400];
        let ready = engine.gains(track, 0.0, 4.0, &mut gains);
        (ready, gains, engine.level_change(track))
    });
    (engine.stage(), engine.missing(), tracks.collect())
}

#[test]
fn edits_during_analysis_end_with_the_result_a_fresh_start_gives() {
    let (root, _) = template();
    let project = root.clone();
    // An edit soon after another hides whether it refreshed the result itself, so wait often.
    property(acts(8, 2, 12), move |cx, acts| {
        let analysis = AnalysisSession::preparing_with_auto_start;
        let mut engine = open(&copy_of(&project), analysis());
        for act in acts {
            match act {
                Act::Say {
                    start,
                    quarters,
                    who,
                    changed,
                } => say(&mut engine, start, quarters, who, changed),
                Act::Remove(which) => {
                    if let Some(example) = pick(&engine.examples(), which) {
                        engine.remove_example(example.id);
                    }
                }
                Act::Undo => engine.undo(),
                Act::Redo => engine.redo(),
                Act::Turn(setting, value) => {
                    engine.turn_sound(setting, value);
                    engine.settle_sound();
                }
                Act::Silence => engine.toggle_silencing(),
                Act::MatchLevels => engine.toggle_level_match(),
                Act::ResetSound => engine.reset_sound(),
                Act::UndoSound => engine.undo_sound(),
                Act::Reopen(_) => engine = reopen(engine, analysis()),
                Act::Wait => {
                    rest(&mut engine);
                }
            }
            // The interface ticks between any two actions.
            engine.tick();
        }
        rest(&mut engine);
        let shown = result(&engine);
        cx.collect(format!("{:?}", shown.0));
        let mut fresh = reopen(engine, analysis());
        rest(&mut fresh);
        let fresh_result = result(&fresh);
        assert_eq!((shown.0, shown.1), (fresh_result.0, fresh_result.1));
        // Old gains may stay visible while an example is missing; nothing can be exported then.
        if shown.0 == Stage::Ready {
            assert!(shown == fresh_result, "gains differ from a fresh start");
        }
        assert!(fresh.close());
    })
    // Random sequences seldom end this way: one undo, with nothing after it to refresh the result.
    .example(vec![
        Act::Say {
            start: 8,
            quarters: 1,
            who: 2,
            changed: None,
        },
        Act::Wait,
        Act::Undo,
    ])
    .id("fresh_result")
    .seed(138)
    .runs(25)
    .failure_dir("none")
    .slow_case_ms(None)
    .total_generation_timeout_ms(None)
    .check();
    std::fs::remove_dir_all(root).unwrap();
}
