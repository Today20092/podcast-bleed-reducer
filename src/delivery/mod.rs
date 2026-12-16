//! Final render and validated WAV delivery.
//!
//! [`prepare_render`] writes an accepted result to private files; the export functions encode
//! an accepted render for delivery. Both publish atomically, and only while the project,
//! sources and [`RenderGeneration`] still match the job.
mod render;
mod settings;
mod wav_encoder;

pub(crate) use render::RenderRecord;
pub use render::{
    PreparedSupervisedRender, PublishedSupervisedRender, SupervisedRenderSnapshot, prepare_render,
};
pub(crate) use settings::check_riff_size;
pub use settings::{ExportEncoding, ExportLayout, ExportSettings};
use settings::{fits_riff, source_format};
use wav_encoder::encode_delivery;

use crate::{
    Project, RenderBlocker, RenderState, SourceStamp, parallel::try_map, storage::AtomicOutput,
    validate_cancellable,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError, atomic::AtomicBool},
};

/// Counts sound-changing edits; a render or export publishes only for the count it started from.
#[derive(Default)]
pub struct RenderGeneration(Mutex<u64>);

impl RenderGeneration {
    pub fn current(&self) -> u64 {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Counting on past a poisoned lock is safe: it stays poisoned, so nothing can publish.
    pub fn invalidate(&self) {
        let mut value = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *value = value.wrapping_add(1);
    }
    /// Publication keeps this guard through its final commit, so no edit can slip between.
    /// Fails for good once a commit panicked, because its outputs may be inconsistent.
    fn hold(&self) -> Result<MutexGuard<'_, u64>, RenderBlocker> {
        self.0.lock().map_err(|_| {
            RenderBlocker(
                "An earlier publication stopped unexpectedly. Restart CleanSlate, then try again."
                    .into(),
            )
        })
    }
}

#[cfg(test)]
#[test]
fn a_panicked_publication_refuses_every_later_one() {
    let generation = RenderGeneration::default();
    let commit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = generation.hold().unwrap();
        panic!("commit stopped halfway");
    }));
    assert!(commit.is_err());
    assert!(generation.hold().is_err());
    generation.invalidate();
    assert_eq!(generation.current(), 1);
    assert!(generation.hold().is_err(), "counting does not clear it");
}

#[derive(Deserialize)]
struct Report {
    output: Output,
}

#[derive(Deserialize)]
struct Output {
    stems: Vec<String>,
}

pub struct PreparedExport {
    output: AtomicOutput,
    project: std::path::PathBuf,
    identity: String,
    /// The accepted render, stamped before its verification.
    inputs: Vec<SourceStamp>,
    /// The verified copies, stamped once every one of them was complete.
    files: Vec<SourceStamp>,
}

/// One accepted rendered track and the name it is delivered under.
struct PlannedFile {
    name: String,
    rendered: PathBuf,
    sha256: String,
}

struct DeliveryPlan {
    files: Vec<PlannedFile>,
    /// The report and rendered audio, stamped before they were verified.
    inputs: Vec<SourceStamp>,
}

pub fn prepare_export(
    project: &Project,
    destination: &Path,
    cancelled: Option<&AtomicBool>,
) -> Result<PreparedExport, RenderBlocker> {
    project.validate_sources_cancellable(cancelled)?;
    let plan = delivery_plan(project, &[], cancelled, ExportLayout::SeparateMono)?;
    check_destination(destination)?;
    let output = AtomicOutput::new(destination)?;
    let names = try_map(&plan.files, |file| {
        crate::storage::check_cancelled(cancelled)?;
        if fs::metadata(&file.rendered)?
            .len()
            .checked_sub(8)
            .is_none_or(|payload| !fits_riff(payload))
        {
            return Err(RenderBlocker("The private float intermediate exceeds RIFF. Export with 24-bit PCM settings or use a shorter recording.".into()));
        }
        let path = output.path(&file.name);
        if copy_hashed(&file.rendered, &path, cancelled)? != file.sha256 {
            return Err(RenderBlocker(
                "Rendered audio changed during the delivery copy.".into(),
            ));
        }
        Ok(file.name.clone())
    })?;
    PreparedExport::complete(output, project, plan.inputs, &names, cancelled)
}

/// Copies and syncs one file, returning the digest of the bytes written.
fn copy_hashed(
    from: &Path,
    to: &Path,
    cancelled: Option<&AtomicBool>,
) -> Result<String, RenderBlocker> {
    let mut input = crate::storage::SourceReader::open(from)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(|e| crate::storage::context("create exported WAV", to, e))?;
    let mut hash = Sha256::new();
    let mut block = [0; 65_536];
    loop {
        crate::storage::check_cancelled(cancelled)?;
        let count = input.read(&mut block)?;
        if count == 0 {
            break;
        }
        hash.update(&block[..count]);
        output
            .write_all(&block[..count])
            .map_err(|e| crate::storage::context("write exported WAV", to, e))?;
    }
    output
        .sync_all()
        .map_err(|e| crate::storage::context("flush exported WAV", to, e))?;
    Ok(format!("{:x}", hash.finalize()))
}

impl PreparedExport {
    fn complete(
        output: AtomicOutput,
        project: &Project,
        inputs: Vec<SourceStamp>,
        names: &[String],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        let files = names
            .iter()
            .map(|name| SourceStamp::read(&output.path(name)))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            output,
            project: project.path().into(),
            identity: project.delivery_identity()?,
            inputs,
            files,
        })
    }

    /// Everything was hashed while preparing. Unchanged stamps on the sources, the accepted
    /// render and the copies show that those checks still hold.
    pub fn publish(
        self,
        project: &Project,
        generation: &RenderGeneration,
        expected: u64,
        cancelled: Option<&AtomicBool>,
    ) -> Result<(), RenderBlocker> {
        self.output.sync_all()?;
        let guard = generation.hold()?;
        if *guard != expected
            || project.path() != self.project
            || project.delivery_identity()? != self.identity
            || Project::saved_delivery_identity(project.path())? != self.identity
        {
            return Err(RenderBlocker(
                "Delivery became obsolete before publication; previous outputs retained.".into(),
            ));
        }
        check_sources(project)?;
        if !self.inputs.iter().all(SourceStamp::is_current) {
            return Err(RenderBlocker(
                "Accepted rendered audio changed during delivery.".into(),
            ));
        }
        if !self.files.iter().all(SourceStamp::is_current) {
            return Err(RenderBlocker(
                "Delivery copies no longer match the accepted render.".into(),
            ));
        }
        crate::storage::check_cancelled(cancelled)?;
        self.output.commit()
    }
}

pub fn prepare_export_with_settings(
    project: &Project,
    destination: &Path,
    settings: ExportSettings,
    cancelled: Option<&AtomicBool>,
) -> Result<PreparedExport, RenderBlocker> {
    prepare_export_in_order(
        project,
        destination,
        settings,
        &(0..project.sources.len()).collect::<Vec<_>>(),
        cancelled,
    )
}

pub fn prepare_export_in_order(
    project: &Project,
    destination: &Path,
    settings: ExportSettings,
    source_order: &[usize],
    cancelled: Option<&AtomicBool>,
) -> Result<PreparedExport, RenderBlocker> {
    prepare_verified_export(project, destination, settings, source_order, &[], cancelled)
}

/// Like [`prepare_export_in_order`], but a source or rendered file whose stamp is in `verified`
/// is not hashed or decoded again: the render that hashed it moments ago proved it.
pub(crate) fn prepare_verified_export(
    project: &Project,
    destination: &Path,
    settings: ExportSettings,
    source_order: &[usize],
    verified: &[SourceStamp],
    cancelled: Option<&AtomicBool>,
) -> Result<PreparedExport, RenderBlocker> {
    if source_order.len() != project.sources.len()
        || source_order
            .iter()
            .any(|index| *index >= project.sources.len())
        || source_order.iter().copied().collect::<HashSet<_>>().len() != source_order.len()
    {
        return Err(RenderBlocker(
            "Export order must include every accepted track exactly once.".into(),
        ));
    }
    if !project
        .source_stamps()?
        .iter()
        .all(|stamp| verified.contains(stamp))
        || project.validate_interactive_sources().is_err()
    {
        project.validate_sources_cancellable(cancelled)?;
    }
    settings.validate_layout(project)?;
    let plan = delivery_plan(project, verified, cancelled, settings.layout)?;
    check_destination(destination)?;
    let output = AtomicOutput::new(destination)?;
    let ordered = source_order
        .iter()
        .map(|&index| (index, &plan.files[index]));
    let groups: Vec<_> = if settings.layout == ExportLayout::Multichannel {
        vec![(
            "session-clean.wav".to_owned(),
            ordered.map(|(_, file)| file.rendered.clone()).collect(),
            source_order[0],
        )]
    } else {
        ordered
            .map(|(index, file)| (file.name.clone(), vec![file.rendered.clone()], index))
            .collect()
    };
    let names = try_map(groups, |(name, paths, index)| {
        crate::storage::check_cancelled(cancelled)?;
        let source = &project.sources[index];
        let (format, bext) = source_format(source)?;
        let path = output.path(&name);
        encode_delivery(
            &paths,
            &path,
            settings.encoding.format(format),
            bext.as_ref(),
            source.metadata.grid.frame_count,
            cancelled,
        )?;
        let metadata = crate::SourceMetadata::read_cancellable(&path, cancelled)?;
        if metadata.grid != source.metadata.grid
            || metadata.timing_origin != source.metadata.timing_origin
            || usize::from(metadata.channels) != paths.len()
        {
            return Err(RenderBlocker("Delivery grid or timing changed.".into()));
        }
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .and_then(|f| f.sync_all())
            .map_err(|e| crate::storage::context("flush exported WAV", &path, e))?;
        Ok(name)
    })?;
    PreparedExport::complete(output, project, plan.inputs, &names, cancelled)
}

/// Confirms at publication that no source changed since it was hashed. Opening each one first
/// tells a disconnected drive apart from a changed recording.
fn check_sources(project: &Project) -> Result<(), RenderBlocker> {
    for source in &project.sources {
        crate::storage::SourceReader::open(&source.path)?;
    }
    Ok(project.validate_interactive_sources()?)
}

fn check_destination(destination: &Path) -> Result<(), RenderBlocker> {
    if destination.exists()
        && fs::read_dir(destination)
            .map_err(|e| crate::storage::context("inspect export folder", destination, e))?
            .next()
            .transpose()
            .map_err(|e| crate::storage::context("inspect export folder", destination, e))?
            .is_some()
    {
        return Err(RenderBlocker(format!(
            "Export destination '{}' is not empty. Choose a new export folder; existing files were retained.",
            destination.display()
        )));
    }
    Ok(())
}

pub fn export(
    project: &Project,
    destination: &Path,
    cancelled: Option<&AtomicBool>,
) -> Result<(), RenderBlocker> {
    let generation = RenderGeneration::default();
    prepare_export(project, destination, cancelled)?.publish(
        project,
        &generation,
        generation.current(),
        cancelled,
    )
}
pub fn validate_export(project: &Project) -> Result<(), RenderBlocker> {
    project.validate_sources()?;
    delivery_plan(project, &[], None, ExportLayout::SeparateMono).map(|_| ())
}

fn delivery_plan(
    project: &Project,
    verified: &[SourceStamp],
    cancelled: Option<&AtomicBool>,
    layout: ExportLayout,
) -> Result<DeliveryPlan, RenderBlocker> {
    project.require_alignment()?;
    let RenderState::Current { identity } = project.render() else {
        return Err(RenderBlocker(
            "only a current render can be exported".into(),
        ));
    };
    let mut inputs = vec![SourceStamp::read(identity)?];
    let report: Report = serde_json::from_slice(&fs::read(identity)?)
        .map_err(|error| RenderBlocker(error.to_string()))?;
    let record = project.render_record().ok_or_else(|| RenderBlocker("A report path is not an accepted supervised render; Analyze and render before exporting.".into()))?;
    {
        if record.report != *identity
            || !record.snapshot.matches(project)
            || crate::storage::fingerprint_cancellable(identity, cancelled)? != record.report_sha256
            || record
                .files
                .iter()
                .map(|file| &file.name)
                .ne(report.output.stems.iter())
        {
            return Err(RenderBlocker(
                "Accepted render provenance changed; render again before export.".into(),
            ));
        }
        let directory = identity.parent().unwrap_or(Path::new("."));
        for file in &record.files {
            inputs.push(SourceStamp::read(&directory.join(&file.name))?);
        }
        try_map(record.files.iter().zip(&inputs[1..]), |(file, stamp)| {
            if verified.contains(stamp) {
                return Ok(());
            }
            let path = directory.join(&file.name);
            if crate::storage::fingerprint_cancellable(&path, cancelled)? != file.sha256
                || crate::SourceMetadata::read_cancellable(&path, cancelled)? != file.metadata
            {
                return Err(RenderBlocker(
                    "Accepted rendered audio changed; final export is blocked.".into(),
                ));
            }
            Ok(())
        })?;
    }
    if report.output.stems.len() != project.sources.len() {
        return Err(RenderBlocker(
            "render report does not match the project".into(),
        ));
    }
    let names = project
        .sources
        .iter()
        .map(|source| {
            source
                .path
                .file_stem()
                .and_then(|name| name.to_str())
                .map(|stem| {
                    source.channel.map_or_else(
                        || format!("{stem}-clean.wav"),
                        |channel| format!("{stem}-ch{}-clean.wav", channel + 1),
                    )
                })
                .ok_or_else(|| RenderBlocker("source has no usable file name".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if layout == ExportLayout::SeparateMono
        && names
            .iter()
            .map(|name| name.to_lowercase())
            .collect::<HashSet<_>>()
            .len()
            != names.len()
    {
        return Err(RenderBlocker("source names collide at export".into()));
    }
    let rendered = report
        .output
        .stems
        .into_iter()
        .map(|rendered| {
            let rendered = Path::new(&rendered);
            if rendered.file_name() != Some(rendered.as_os_str())
                || !rendered
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
            {
                return Err(RenderBlocker(
                    "render report contains a non-WAV or unsafe path".into(),
                ));
            }
            Ok(identity.parent().unwrap_or(Path::new(".")).join(rendered))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if inputs[1..].iter().all(|stamp| verified.contains(stamp)) {
        let metadata: Vec<_> = record.files.iter().map(|file| file.metadata).collect();
        crate::audio_io::validate_source_metadata(&metadata)?;
    } else {
        validate_cancellable(&rendered, cancelled)?;
    }
    let files = names
        .into_iter()
        .zip(rendered)
        .zip(&record.files)
        .map(|((name, rendered), file)| PlannedFile {
            name,
            rendered,
            sha256: file.sha256.clone(),
        })
        .collect();
    Ok(DeliveryPlan { files, inputs })
}
