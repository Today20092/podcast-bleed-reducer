//! Times each wait of the owner on real files. Run it with `docs/development.md#benchmarks`.
use super::*;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

/// How often the Blood window ticks.
const TICK: Duration = Duration::from_millis(50);

fn digest(value: &impl std::fmt::Debug) -> String {
    crate::storage::sha256_hex(format!("{value:?}"))
}

/// Tick like the window until nothing runs, then return the stage and the elapsed milliseconds.
fn wait(engine: &mut Engine, started: Instant, tick: Duration) -> (Stage, f64) {
    loop {
        std::thread::sleep(tick);
        engine.tick();
        let stage = engine.stage();
        let busy = matches!(stage, Stage::Loading | Stage::Working | Stage::Exporting);
        if !busy && !engine.0.readiness_due {
            return (stage, started.elapsed().as_secs_f64() * 1000.0);
        }
        assert!(started.elapsed() < Duration::from_secs(600), "{stage:?}");
    }
}

fn open() -> Engine {
    let app = CleanSlateApp {
        app_dialog: Some(crate::app::AppDialog::Support),
        ..CleanSlateApp::default()
    };
    let mut engine = Engine(app, None);
    engine.0.analysis = crate::analysis_session::AnalysisSession::preparing_with_auto_start();
    engine
}

/// Everything the result is made of, so two builds can be compared bit for bit.
fn result(engine: &Engine) -> serde_json::Value {
    let analysis = &engine.0.analysis;
    let evidence = analysis.result.as_ref().unwrap();
    serde_json::json!({
        "examples": digest(&engine.examples()),
        "ownership": digest(&evidence.ownership),
        "temporal": digest(&evidence.temporal),
        "envelopes": digest(&analysis.preview.as_ref().unwrap().envelopes),
        "levels": digest(&analysis.effective.as_ref().unwrap().levels),
    })
}

#[test]
#[ignore = "times real recordings named in CLEANSLATE_SPEED_FILES; run with --ignored --nocapture"]
fn time_every_wait() {
    let files = std::env::var("CLEANSLATE_SPEED_FILES").expect("files separated by ;");
    let paths: Vec<PathBuf> = files.split(';').map(PathBuf::from).collect();
    let tick = std::env::var("CLEANSLATE_SPEED_TICK_MS").map_or(TICK, |ms| {
        Duration::from_millis(ms.parse().expect("whole milliseconds"))
    });
    // Unit tests keep their working storage in a temporary folder of this process.
    let root = crate::storage::root().unwrap();
    assert!(root.starts_with(std::env::temp_dir()) && !root.exists());
    let mut times = serde_json::Map::new();
    let mut results = serde_json::Map::new();

    let mut engine = open();
    // The file dialog answers between two ticks.
    let (answer, answers) = mpsc::channel();
    engine.1 = Some(answers);
    let started = Instant::now();
    answer
        .send(Some(DialogAnswer::Import(paths.clone())))
        .unwrap();
    let mut loaded = 0.0;
    let (stage, draft) = loop {
        std::thread::sleep(tick);
        engine.tick();
        let stage = engine.stage();
        let now = started.elapsed().as_secs_f64() * 1000.0;
        if loaded == 0.0 && stage != Stage::Loading {
            loaded = now;
        }
        if !matches!(stage, Stage::Loading | Stage::Working) && !engine.0.readiness_due {
            break (stage, now);
        }
        assert!(now < 600_000.0, "{stage:?}");
    };
    assert_eq!(stage, Stage::Draft, "{}", engine.status());
    times.insert("import_loaded".into(), loaded.into());
    times.insert("import_draft".into(), draft.into());
    results.insert("draft".into(), result(&engine));

    // The first correction also confirms the draft; the second one starts from owner examples.
    for step in ["correct_first", "correct_again"] {
        let example = engine.examples()[0];
        let talking: Vec<usize> = (0..32).filter(|t| example.talking >> t & 1 == 1).collect();
        let started = Instant::now();
        assert!(engine.say_who_talks(
            example.start + 0.1,
            example.end - 0.1,
            &talking,
            Some(example.id)
        ));
        let (stage, ms) = wait(&mut engine, started, tick);
        assert_eq!(stage, Stage::Ready, "{}", engine.status());
        times.insert(step.into(), ms.into());
        results.insert(step.into(), result(&engine));
    }

    let started = Instant::now();
    engine.turn_sound(0, -9.0);
    engine.settle_sound();
    times.insert("sound".into(), wait(&mut engine, started, tick).1.into());
    results.insert("sound".into(), result(&engine));
    let started = Instant::now();
    engine.toggle_level_match();
    times.insert(
        "level_match".into(),
        wait(&mut engine, started, tick).1.into(),
    );
    results.insert("level_match".into(), result(&engine));

    let folder = root.join("out");
    let started = Instant::now();
    engine.answered(DialogAnswer::ExportDestination(folder.clone()));
    let (stage, ms) = wait(&mut engine, started, tick);
    assert_eq!(stage, Stage::Exported, "{}", engine.status());
    times.insert("export".into(), ms.into());
    let mut exported: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "wav"))
        .collect();
    exported.sort();
    assert_eq!(exported.len(), paths.len());
    let wavs: Vec<_> = exported
        .iter()
        .map(|path| crate::storage::hex(Sha256::digest(std::fs::read(path).unwrap()).as_slice()))
        .collect();
    results.insert("export".into(), wavs.into());

    let project = engine.0.project.as_ref().unwrap().path().to_owned();
    assert!(engine.close());
    drop(engine);
    let mut engine = open();
    let started = Instant::now();
    engine.answered(DialogAnswer::Open(project));
    let (stage, ms) = wait(&mut engine, started, tick);
    assert!(
        matches!(stage, Stage::Ready | Stage::Exported),
        "{stage:?} {}",
        engine.status()
    );
    times.insert("reopen".into(), ms.into());
    results.insert("reopen".into(), result(&engine));
    drop(engine);
    std::fs::remove_dir_all(root).unwrap();

    let report = serde_json::json!({ "ms": times, "results": results });
    println!("SPEED {report}");
}
