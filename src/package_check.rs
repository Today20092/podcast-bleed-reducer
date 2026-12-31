//! Offline smoke test executed by the shipped executable.
use crate::{Project, RenderBlocker, TICKS_PER_SECOND, TimeRange};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU8},
};

struct TemporaryDir(PathBuf);

impl Drop for TemporaryDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `check` in a new directory. A failed check outranks a failed cleanup.
fn in_temporary_dir(
    root: PathBuf,
    check: impl FnOnce(&Path) -> Result<(), RenderBlocker>,
) -> Result<(), RenderBlocker> {
    std::fs::create_dir_all(&root).map_err(|e| RenderBlocker(e.to_string()))?;
    let root = TemporaryDir(root);
    check(&root.0)?;
    std::fs::remove_dir_all(&root.0).map_err(|e| RenderBlocker(e.to_string()))
}

/// Runs [`package_self_check`], prints the outcome and writes it to `report`. Returns whether it passed.
pub fn report_package_self_check(report: Option<&Path>) -> bool {
    let result = package_self_check();
    let text = match &result {
        Ok(()) => "PASS: offline model inference, analysis, project save/reopen, render and cancellation.\n".to_string(),
        Err(error) => format!("FAIL: {error}\n"),
    };
    print!("{text}");
    if let Some(path) = report
        && let Err(error) = std::fs::write(path, &text)
    {
        eprintln!("Cannot write package check report: {error}");
        return false;
    }
    result.is_ok()
}

pub fn package_self_check() -> Result<(), RenderBlocker> {
    let root = std::env::temp_dir().join(format!(
        "cleanslate-package-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| RenderBlocker(e.to_string()))?
            .as_nanos()
    ));
    in_temporary_dir(root, |root| {
        let mut paths = Vec::new();
        for track in 0..2 {
            let path = root.join(format!("speaker-{track}.wav"));
            let mut format = bwavfile::WaveFmt::new_pcm_mono(16000, 32);
            format.tag = 3;
            let mut writer = bwavfile::WaveWriter::create(&path, format)
                .map_err(|e| RenderBlocker(e.to_string()))?
                .audio_frame_writer()
                .map_err(|e| RenderBlocker(e.to_string()))?;
            let samples: Vec<f32> = (0..64000)
                .map(|frame| {
                    let active = if track == 0 {
                        8000..24000
                    } else {
                        32000..48000
                    };
                    if active.contains(&frame) {
                        (frame as f32 * (0.07 + track as f32 * 0.03)).sin() * 0.1
                    } else {
                        0.0
                    }
                })
                .collect();
            writer
                .write_frames(&samples)
                .map_err(|e| RenderBlocker(e.to_string()))?;
            writer.end().map_err(|e| RenderBlocker(e.to_string()))?;
            paths.push(path);
        }
        let mut project = Project::create(root.join("smoke.cleanslate"), paths)
            .map_err(|e| RenderBlocker(e.to_string()))?;
        project
            .set_supplied_alignment(true)
            .map_err(|e| RenderBlocker(e.to_string()))?;
        project
            .add_reference_label(TimeRange::new(0, TICKS_PER_SECOND / 4)?, vec![], &[])
            .map_err(|e| RenderBlocker(e.to_string()))?;
        for (track, start) in [TICKS_PER_SECOND / 2, 2 * TICKS_PER_SECOND]
            .into_iter()
            .enumerate()
        {
            project
                .add_reference_label(
                    TimeRange::new(start, start + TICKS_PER_SECOND)?,
                    vec![project.sources[track].speaker_id],
                    &[],
                )
                .map_err(|e| RenderBlocker(e.to_string()))?;
        }
        let progress = AtomicU8::new(0);
        let mut worker = crate::EditorAnalysisWorker::default();
        let analysis = worker.analyze(
            &project,
            &root.join("cache"),
            &progress,
            &AtomicBool::new(false),
        )?;
        let effective = analysis.install(
            &mut project,
            &mut crate::EffectiveEnvelopeCache::default(),
            None,
        )?;
        let snapshot = crate::SupervisedRenderSnapshot::capture(&project, &analysis, &effective)?;
        let generation = crate::RenderGeneration::default();
        crate::prepare_render(
            &project,
            &analysis,
            &effective,
            &snapshot,
            &root.join("output"),
            crate::ExportEncoding::PreserveSource,
            &progress,
            None,
        )?
        .publish(&project, &generation, generation.current(), None)?
        .accept(&mut project)?;
        let reopened = Project::open(project.path()).map_err(|e| RenderBlocker(e.to_string()))?;
        if reopened.reference_labels().len() != 3 || reopened.analysis_recipe().is_none() {
            return Err(RenderBlocker("Package project round trip failed.".into()));
        }
        if worker
            .analyze(
                &reopened,
                &root.join("cache"),
                &progress,
                &AtomicBool::new(true),
            )
            .is_ok()
        {
            return Err(RenderBlocker("Package cancellation check failed.".into()));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_dir_is_removed_and_cleanup_never_hides_a_failed_check() {
        let root = std::env::temp_dir().join(format!("cleanslate-check-{}", std::process::id()));
        let run = |check: fn(&Path) -> Result<(), RenderBlocker>| {
            let result = in_temporary_dir(root.clone(), check);
            assert!(!root.exists());
            result.map_err(|error| error.to_string())
        };
        run(|_| Ok(())).unwrap();
        assert_eq!(
            run(|_| Err(RenderBlocker("check".into()))).unwrap_err(),
            "check"
        );
        // Removing the directory early makes the cleanup itself fail.
        run(|root| {
            std::fs::remove_dir_all(root).unwrap();
            Ok(())
        })
        .unwrap_err();
        assert_eq!(
            run(|root| {
                std::fs::remove_dir_all(root).unwrap();
                Err(RenderBlocker("check".into()))
            })
            .unwrap_err(),
            "check"
        );
        let panicked = std::panic::catch_unwind(|| {
            in_temporary_dir(root.clone(), |_| panic!("injected check panic"))
        });
        assert!(panicked.is_err());
        assert!(!root.exists());
    }
}
