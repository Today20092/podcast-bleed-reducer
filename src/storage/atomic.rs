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
        fs::rename(&staging, path)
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
            let path = parent.join(format!(
                ".{name}.{}.{nonce}.{sequence}.tmp",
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
        if self.destination.exists() {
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
        fs::rename(&self.staging, &self.destination)
            .map_err(|e| context("publish completed output", &self.destination, e))?;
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
    fn disk_full_during_final_flush_never_publishes_or_replaces_previous_output() {
        let root = crate::audio_io::multichannel_tests::root();
        let destination = root.join("delivery");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("accepted.wav"), b"keep").unwrap();
        let output = AtomicOutput::new(&destination).unwrap();
        let staging = output.staging.clone();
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
