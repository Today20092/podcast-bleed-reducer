//! Opt-in bounded UI-call observations, never presentation FPS.
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs::OpenOptions, io::Write, path::PathBuf, time::Instant};
static OPENS: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Observation {
    path: PathBuf,
    last: Option<Instant>,
    samples: Vec<(f64, f64)>,
}
impl Observation {
    pub(crate) fn from_environment() -> Option<Self> {
        std::env::var_os("CLEANSLATE_GATE_UI_OBSERVATION").map(|path| Self {
            path: PathBuf::from(path).with_extension(format!(
                "open-{}.csv",
                OPENS.fetch_add(1, Ordering::Relaxed) + 1
            )),
            last: None,
            samples: Vec::with_capacity(4096),
        })
    }
    pub(crate) fn record(&mut self, start: Instant) {
        if self.samples.len() < 4096 {
            self.samples.push((
                self.last.map_or(0.0, |last| {
                    start.duration_since(last).as_secs_f64() * 1000.0
                }),
                start.elapsed().as_secs_f64() * 1000.0,
            ));
        }
        self.last = Some(start);
    }
    pub(crate) fn finish(&self) {
        let result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&self.path)?;
            writeln!(file, "ui_entry_interval_ms,ui_body_ms")?;
            for (interval, work) in &self.samples {
                writeln!(file, "{interval:.6},{work:.6}")?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("UI observation could not be saved: {error}");
        }
    }
}
