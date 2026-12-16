//! Named saves, local recovery copies and reopening.
use super::{Project, RenderState, WorkflowStep, invalid, invalid_json};
use crate::SourceStamp;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Before a write replaces a project file that still holds manual gain edits or protections,
/// keep an untouched copy beside it. An earlier copy is never overwritten.
fn keep_gain_edit_backup(path: &Path) -> io::Result<()> {
    #[derive(serde::Deserialize)]
    struct Saved {
        #[serde(default)]
        manual_edits: Vec<serde::de::IgnoredAny>,
        #[serde(default)]
        bound_protections: Vec<serde::de::IgnoredAny>,
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let holds_gain_edits = serde_json::from_slice::<Saved>(&bytes)
        .is_ok_and(|s| !s.manual_edits.is_empty() || !s.bound_protections.is_empty());
    if !holds_gain_edits {
        return Ok(());
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut copy = 1;
    loop {
        let number = if copy == 1 {
            String::new()
        } else {
            format!("-{copy}")
        };
        let backup = path.with_file_name(format!("{stem}.gain-edits-backup{number}.cleanslate"));
        match fs::read(&backup) {
            Ok(kept) if kept == bytes => return Ok(()),
            Ok(_) => copy += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return crate::storage::atomic_save(&backup, &bytes);
            }
            Err(error) => return Err(error),
        }
    }
}

impl Project {
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let mut project: Self = serde_json::from_slice(&fs::read(&path)?).map_err(invalid_json)?;
        project.path = path;
        project.validate_contract()?;
        if !project.manual_edits.is_empty() || !project.bound_protections.is_empty() {
            project.manual_edits.clear();
            project.bound_protections.clear();
            project.removed_gain_edits = true;
            project.invalidate("Manual gain edits and protections are no longer applied; Analyze again for automatic gain.");
        }
        if !project.is_recovery_copy() {
            project.named_destination = Some(fs::canonicalize(&project.path)?);
            project.recovery_path = None;
            project.named_snapshot = Some(project.content_identity()?);
        }
        if project.analysis_recipe.as_ref().is_some_and(|recipe| {
            !recipe
                .feature_recipe
                .starts_with(crate::EDITOR_ANALYSIS_RECIPE)
        }) {
            project.invalidate(
                "Analysis recipe changed; Analyze once to enable the current gap control.",
            );
        }
        if project.legacy_native_analysis
            || project
                .analysis_recipe
                .as_ref()
                .is_some_and(|recipe| recipe.model_sha256.is_some())
        {
            project.invalidate("Experimental native analysis was removed. Labels are preserved; Analyze again for acoustic results.");
            project.legacy_native_analysis = false;
        }
        for source in &mut project.sources {
            source.loaded_stamp = SourceStamp::read_source(&source.audio_source()).ok();
        }
        let fingerprints = crate::AudioSource::fingerprints(&project.audio_sources(), None);
        for (source, fingerprint) in project.sources.iter_mut().zip(&fingerprints) {
            source.available = source.matches_disk(fingerprint);
        }
        if project.sources.iter().any(|source| !source.available) {
            project.step = WorkflowStep::Import;
            project.invalidate("Source recordings changed or are missing. Human decisions remain recorded; relink and review before they apply.");
        } else if matches!(&project.render, RenderState::Current { identity } if !identity.is_file())
        {
            project.step = WorkflowStep::Process;
            project.render = RenderState::Stale;
        }
        project.rebuild_runtime()?;
        project.unsaved_changes = project.named_snapshot.is_none()
            || Some(project.content_identity()?) != project.named_snapshot;
        Ok(project)
    }

    /// Returns once the project is on disk, replacing any recovery save still queued.
    pub fn save(&self) -> io::Result<()> {
        self.validate_contract()?;
        self.save_validated()?;
        self.flush_recovery()
    }

    /// Save after an edit whose contract was already checked.
    pub(super) fn save_validated(&self) -> io::Result<()> {
        let bytes = self.saved_bytes()?;
        if self.deferred_save {
            return Ok(());
        }
        if self.removed_gain_edits {
            keep_gain_edit_backup(&self.path)?;
        }
        let Some(recovery) = &self.recovery else {
            return crate::storage::atomic_save(&self.path, &bytes);
        };
        recovery.put(self.path.clone(), bytes);
        recovery.start();
        Ok(())
    }

    /// Later edits return before their recovery file is written. Call `flush_recovery`
    /// before anything else reads that file.
    pub(crate) fn save_in_background(&mut self) {
        self.recovery.get_or_insert_default();
    }

    /// Wait until every edit made so far is in the recovery file.
    pub(crate) fn flush_recovery(&self) -> io::Result<()> {
        self.recovery
            .as_ref()
            .map_or(Ok(()), |recovery| recovery.flush())
    }

    /// A recovery save is running, or failed without having been reported.
    pub(crate) fn recovery_needs_attention(&self) -> bool {
        self.recovery
            .as_ref()
            .is_some_and(|recovery| recovery.needs_attention())
    }

    pub(crate) fn take_recovery_error(&self) -> Option<String> {
        self.recovery.as_ref()?.take_error()
    }

    fn saved_bytes(&self) -> io::Result<Vec<u8>> {
        if !self.runtime_order.is_empty()
            && self.runtime_order != self.sources.iter().map(|s| s.track_id).collect::<Vec<_>>()
        {
            return Err(invalid(
                "Use reorder_tracks to change track order without transferring decisions.",
            ));
        }
        serde_json::to_vec_pretty(self).map_err(invalid_json)
    }

    /// Whether the opened file held manual gain edits or protections, which are not applied.
    pub fn had_gain_edits(&self) -> bool {
        self.removed_gain_edits
    }

    pub fn save_destination(&self) -> Option<&Path> {
        self.named_destination.as_deref()
    }

    fn is_recovery_copy(&self) -> bool {
        crate::storage::is_local_project(&self.path)
            && self.recovery_path.as_ref().is_some_and(|recovery| {
                fs::canonicalize(recovery)
                    .ok()
                    .zip(fs::canonicalize(&self.path).ok())
                    .is_some_and(|(a, b)| a == b)
            })
    }

    pub fn save_warning(&self) -> Option<&str> {
        self.save_warning.as_deref()
    }

    pub(super) fn content_identity(&self) -> io::Result<String> {
        // `named_snapshot` digests in existing projects hash serde_json's Value form, which sorts
        // keys at every level and widens f32. Serializing `self` directly would change them.
        let mut value = serde_json::to_value(self).map_err(invalid_json)?;
        if let Some(object) = value.as_object_mut() {
            for key in ["named_destination", "recovery_path", "named_snapshot"] {
                object.remove(key);
            }
        }
        crate::storage::json_stream_sha256(&value)
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.unsaved_changes
    }

    pub fn save_named(&mut self) -> io::Result<()> {
        let path = self
            .named_destination
            .clone()
            .ok_or_else(|| invalid("Choose a project destination with Save As."))?;
        self.save_as(&path)
    }

    /// Explicit saves publish a snapshot; automatic editing saves keep using the recovery path.
    pub fn save_as(&mut self, path: &Path) -> io::Result<()> {
        self.validate_contract()?;
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cleanslate"))
        {
            return Err(invalid(
                "Choose a .cleanslate project file; source recordings cannot be replaced.",
            ));
        }
        let path = fs::canonicalize(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?
        .join(
            path.file_name()
                .ok_or_else(|| invalid("Choose a project filename."))?,
        );
        if self.sources.iter().any(|s| {
            fs::canonicalize(&s.path)
                .ok()
                .zip(fs::canonicalize(&path).ok())
                .is_some_and(|(a, b)| a == b)
        }) {
            return Err(invalid("A project cannot replace source media."));
        }
        // A queued write to the old recovery path must not land on top of the named file. If it
        // fails, the save below replaces it.
        let _ = self.flush_recovery();
        let mut next = self.clone();
        if fs::canonicalize(&path)
            .ok()
            .zip(fs::canonicalize(&self.path).ok())
            .is_some_and(|(a, b)| a == b)
        {
            next.path = crate::storage::new_project()?;
        }
        for source in &mut next.sources {
            if source.path.is_relative() {
                let current = source.stamp_is_current();
                source.path = std::env::current_dir()?.join(&source.path);
                if current {
                    source.loaded_stamp = SourceStamp::read_source(&source.audio_source()).ok();
                }
            }
        }
        next.named_destination = Some(path.clone());
        next.named_snapshot = Some(next.content_identity()?);
        next.unsaved_changes = false;
        next.recovery_path = Some(std::path::absolute(&next.path)?);
        let mut snapshot = next.clone();
        snapshot.named_destination = None;
        snapshot.named_snapshot = None;
        snapshot.recovery_path = None;
        snapshot.validate_contract()?;
        keep_gain_edit_backup(&path)?;
        crate::storage::atomic_save(&path, &snapshot.saved_bytes()?)?;
        // The named file is committed: a recovery-association error must not report a failed Save.
        next.save_warning = next.save().err().map(|error| format!("The named project was saved, but local recovery could not remember its destination. Keep the named file and retry Save before relying on recovery: {error}"));
        *self = next;
        Ok(())
    }

    /// GUI autosaves use local storage even when the opened project is on removable media.
    pub(crate) fn localize_for_editing(&mut self) -> io::Result<bool> {
        if self.is_recovery_copy() && !fs::metadata(&self.path)?.permissions().readonly() {
            return Ok(false);
        }
        let previous = self.clone();
        self.path = crate::storage::new_project()?;
        self.recovery_path = Some(self.path.clone());
        if let Err(error) = self.save() {
            *self = previous;
            return Err(error);
        }
        Ok(true)
    }

    pub(crate) fn defer_save(&mut self) {
        self.deferred_save = true;
    }

    pub(crate) fn publish_prepared(&mut self) -> io::Result<()> {
        if self.deferred_save {
            self.deferred_save = false;
            self.save()?;
        }
        Ok(())
    }

    pub(crate) fn saved_sound_identity(path: &Path) -> io::Result<String> {
        let project: Self = serde_json::from_slice(&fs::read(path)?).map_err(invalid_json)?;
        project.validate_contract()?;
        project.sound_identity()
    }

    pub(crate) fn saved_delivery_identity(path: &Path) -> io::Result<String> {
        let project: Self = serde_json::from_slice(&fs::read(path)?).map_err(invalid_json)?;
        project.validate_contract()?;
        project.delivery_identity()
    }
}
