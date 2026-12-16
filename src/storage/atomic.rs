//! Files and directories become visible only after they are complete.
use super::context;
use crate::RenderBlocker;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub(crate) fn atomic_save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "Project requires a file name.")
    })?;
    let staging = parent.join(format!(
        ".{}.{}-{}.tmp",
        name.to_string_lossy(),
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staging)
        .map_err(|e| context("create saved file", path, e))?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&staging, path)?;
        // Best effort: the file is already published, and some filesystems refuse this sync.
        #[cfg(unix)]
        let _ = fs::File::open(if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        })
        .and_then(|directory| directory.sync_all());
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(staging);
    }
    result.map_err(|e| context("save file", path, e))
}

pub(crate) struct AtomicOutput {
    staging: PathBuf,
    destination: PathBuf,
    committed: bool,
}

impl AtomicOutput {
    pub(crate) fn new(destination: &Path) -> Result<Self, RenderBlocker> {
        let parent = destination.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|e| context("create export parent folder", parent, e))?;
        let name = destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("rendered");
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let staging = loop {
            let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // A killed process leaves this folder behind, so its name tells the user what it is.
            let path = parent.join(format!(
                ".{name}.unfinished-export-safe-to-delete.{}.{nonce}.{sequence}.tmp",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => break path,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(context("create temporary output folder", &path, error).into());
                }
            }
        };
        Ok(Self {
            staging,
            destination: destination.into(),
            committed: false,
        })
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.staging.join(name)
    }
    pub(crate) fn write_report(&self, report: &str) -> Result<(), RenderBlocker> {
        let path = self.path("report.json");
        fs::write(&path, report).map_err(|e| context("write render report", &path, e).into())
    }
    pub(crate) fn sync_all(&self) -> Result<(), RenderBlocker> {
        self.sync_with(|path| fs::OpenOptions::new().write(true).open(path)?.sync_all())
    }

    fn sync_with(
        &self,
        mut sync: impl FnMut(&Path) -> std::io::Result<()>,
    ) -> Result<(), RenderBlocker> {
        for entry in fs::read_dir(&self.staging)
            .map_err(|e| context("inspect prepared output", &self.staging, e))?
        {
            let path = entry?.path();
            sync(&path).map_err(|e| context("flush completed output", &path, e))?;
        }
        Ok(())
    }

    pub(crate) fn commit(mut self) -> Result<(), RenderBlocker> {
        let replaced = self.destination.exists();
        if replaced {
            // remove_dir is atomic and refuses a nonempty directory, including a
            // destination filled by another attempt after its initial check.
            fs::remove_dir(&self.destination).map_err(|e| {
                context(
                    "publish output without replacing existing files",
                    &self.destination,
                    e,
                )
            })?;
        }
        if let Err(error) = fs::rename(&self.staging, &self.destination) {
            if replaced {
                // Only an empty folder was removed, so this restores it.
                let _ = fs::create_dir(&self.destination);
            }
            return Err(context("publish completed output", &self.destination, error).into());
        }
        self.committed = true;
        Ok(())
    }
}

impl Drop for AtomicOutput {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_dir_all(&self.staging);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_publish_keeps_the_existing_destination() {
        let root = crate::audio_io::multichannel_tests::root();
        let destination = root.join("delivery");
        fs::create_dir(&destination).unwrap();
        let output = AtomicOutput::new(&destination).unwrap();
        fs::remove_dir(&output.staging).unwrap();
        let error = output.commit().unwrap_err().to_string();
        assert!(error.contains("publish completed output"), "{error}");
        assert!(destination.is_dir());

        fs::write(destination.join("accepted.wav"), b"keep").unwrap();
        let output = AtomicOutput::new(&destination).unwrap();
        assert!(output.commit().is_err());
        assert_eq!(fs::read(destination.join("accepted.wav")).unwrap(), b"keep");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_save_removes_its_temporary_file() {
        let root = crate::audio_io::multichannel_tests::root();
        let occupied = root.join("journal.json");
        fs::create_dir(&occupied).unwrap();
        fs::write(occupied.join("keep"), b"keep").unwrap();
        assert!(atomic_save(&occupied, b"{}").is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert!(occupied.join("keep").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn disk_full_during_final_flush_never_publishes_or_replaces_previous_output() {
        let root = crate::audio_io::multichannel_tests::root();
        let destination = root.join("delivery");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("accepted.wav"), b"keep").unwrap();
        let output = AtomicOutput::new(&destination).unwrap();
        let staging = output.staging.clone();
        let staging_name = staging.file_name().unwrap().to_str().unwrap();
        assert!(staging_name.starts_with(".delivery.unfinished-export-safe-to-delete."));
        fs::write(output.path("new.wav"), b"unfinished").unwrap();
        let error = output
            .sync_with(|_| Err(std::io::ErrorKind::StorageFull.into()))
            .unwrap_err()
            .to_string();
        assert!(error.contains("flush completed output") && error.contains("new.wav"));
        assert!(error.contains("Free space"));
        drop(output);
        assert_eq!(fs::read(destination.join("accepted.wav")).unwrap(), b"keep");
        assert!(!destination.join("new.wav").exists());
        assert!(!staging.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
