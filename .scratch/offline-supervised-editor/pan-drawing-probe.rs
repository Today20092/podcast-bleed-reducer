//! Read-only production waveform probe; unused file-loading entry points never execute.
// The example reuses production modules; their unit tests run in the library target.
#![cfg(not(test))]
#![allow(dead_code, unused_imports)]
use rust_app::*;
#[path = "../../src/appearance.rs"]
mod appearance;
#[path = "../../src/shortcuts.rs"]
mod shortcuts;
mod performance {
    pub use rust_app::performance::Metric;
    // The software probe does not start the native editor's optional recorder.
    pub fn measure(_: Metric) -> Option<()> {
        None
    }
}
#[path = "../../src/editor_drawing.rs"]
mod editor_drawing;
#[path = "../../src/timeline_canvas.rs"]
mod timeline_canvas;
mod timebase {
    pub use rust_app::{Rounding, SourceTimebase, TICKS_PER_SECOND, TimePosition};
}
use rust_app::timeline;

mod example_suggestions {
    #[derive(Clone, Copy, PartialEq)]
    pub struct DraftExample {
        pub speaker: Option<rust_app::SpeakerId>,
        pub range: rust_app::TimeRange,
    }
}
mod storage {
    pub fn atomic_save(_: &std::path::Path, _: &[u8]) -> Result<(), crate::RenderBlocker> {
        unreachable!("probe never saves files")
    }
    pub fn check_cancelled(
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(), crate::RenderBlocker> {
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
            Err(crate::RenderBlocker("Cancelled".into()))
        } else {
            Ok(())
        }
    }
}
pub use editor_drawing::visible_gain_buckets;

fn main() {
    use iced::widget::canvas::Program;
    let project_path = std::env::args().nth(1).expect("saved project path");
    let project_bytes = std::fs::read(&project_path).unwrap();
    let project = Project::open(&project_path).unwrap();
    let follow = std::env::args().nth(2).as_deref() == Some("--follow");
    let real_cache = std::env::args().nth(3);
    let width = std::env::args()
        .nth(4)
        .map_or(1900.0, |value| value.parse().unwrap());
    let cached = std::env::args().nth(5).as_deref() == Some("--cached");
    assert!((1.0..=4096.0).contains(&width));
    let duration = project
        .sources
        .iter()
        .map(|s| s.metadata.grid.duration().unwrap())
        .max()
        .unwrap();
    let mut effective: std::sync::Arc<[_]> = project
        .sources
        .iter()
        .map(|s| {
            GainEnvelope::constant_at_rate(
                s.metadata.grid.frame_count as usize,
                s.metadata.grid.sample_rate,
                0.25,
            )
            .unwrap()
        })
        .collect();
    if let Some(cache) = &real_cache {
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let progress = std::sync::atomic::AtomicU8::new(0);
        let analysis = EditorAnalysisWorker::default()
            .analyze(&project, std::path::Path::new(cache), &progress, &cancel)
            .unwrap();
        let envelopes = EffectiveEnvelopeCache::default()
            .update(
                &project,
                &analysis.temporal,
                project_fade_settings(&project).unwrap(),
                None,
                Some(&cancel),
            )
            .unwrap();
        effective = envelopes.envelopes.clone();
        println!(
            "Workload: actual analyzed envelopes, {} reference labels, {} ownership regions; analysis excluded from drawing timing",
            project.reference_labels().len(),
            analysis.temporal.regions().len()
        );
    }
    let preview = AnalysisPreview {
        stems: project.source_paths(),
        envelopes: effective.clone(),
        parameters: project.parameters(),
    };
    let waveforms: Vec<waveform_cache::WaveformCache> = project
        .sources
        .iter()
        .map(|source| {
            if real_cache.is_some() {
                let waveform = waveform_cache::import_cache(&source.fingerprint, source.metadata)
                    .expect("actual follow probe requires retained waveform cache");
                assert_eq!(
                    waveform.sample_count as u64,
                    source.metadata.grid.frame_count
                );
                assert_eq!(waveform.sample_rate, source.metadata.grid.sample_rate);
                return waveform;
            }
            let mut builder = waveform_cache::WaveformBuilder::default();
            let mut remaining = source.metadata.grid.frame_count as usize;
            while remaining > 0 {
                let count = remaining.min(256);
                builder.push(&[-0.8, 0.9].repeat(128)[..count]);
                remaining -= count;
            }
            builder.finish(source.metadata.grid.sample_rate)
        })
        .collect();
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::default(),
        iced::Pixels(16.0),
    ));
    let tracks = project.sources.len();
    let waveform_states: Vec<_> = (0..tracks)
        .map(|_| timeline_canvas::TimelineCanvasState::default())
        .collect();
    let mut viewport = timeline::TimelineViewport::new(duration);
    for _ in 0..if follow { 1 } else { 8 } {
        viewport.zoom_at(width / 2.0, width, 1.0);
    }
    if follow {
        viewport.seek(duration / 2);
        viewport.center_playhead();
        viewport.lock_playhead();
    }
    let mut times = vec![];
    let frames = if follow { 240 } else { 40 };
    for frame in 0..frames {
        if follow && !cached {
            viewport.seek(duration / 2 + frame * TICKS_PER_SECOND / 60);
            viewport.follow_playhead(timeline::PlaybackScroll::Locked);
        } else if !follow {
            viewport.pan_by_pixels(if frame < 20 { -40.0 } else { 40.0 }, width);
        }
        let start = std::time::Instant::now();
        for i in 0..tracks {
            let waveform = timeline_canvas::TimelineCanvas::waveform(
                &waveforms[i],
                &viewport,
                |_| (),
                Some((&preview, i)),
                false,
            )
            .with_examples(project.reference_labels(), None, None, |_| ())
            .with_revision(if cached { 0 } else { frame });
            std::hint::black_box(waveform.draw(
                &waveform_states[i],
                &renderer,
                &iced::Theme::Dark,
                iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(width, 180.0)),
                iced::mouse::Cursor::Unavailable,
            ));
        }
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "Production waveform {} preparation, {} tracks/{width} columns/{frames} observations, {:.3} visible seconds; software geometry only, excludes raster/GPU/presentation",
        if cached {
            "unchanged cached control"
        } else if follow {
            "locked-follow"
        } else {
            "continuous-pan"
        },
        project.sources.len(),
        viewport.visible_samples() / TICKS_PER_SECOND as f64,
    );
    times.sort_by(f64::total_cmp);
    println!(
        "all waveform canvases: count {} median {:.3} ms p95 {:.3} ms p99 {:.3} ms max {:.3} ms",
        times.len(),
        times[(times.len() as f64 * 0.50).ceil() as usize - 1],
        times[(times.len() as f64 * 0.95).ceil() as usize - 1],
        times[(times.len() as f64 * 0.99).ceil() as usize - 1],
        times[times.len() - 1],
    );
    assert!(
        times[times.len() / 2] < 16.7,
        "waveform preparation exceeds 60 Hz frame budget"
    );
    assert_eq!(
        std::fs::read(project_path).unwrap(),
        project_bytes,
        "probe must preserve saved project"
    );
}
