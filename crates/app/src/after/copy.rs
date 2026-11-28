//! A file put into a folder (Send to a cloud folder or another folder): copied as
//! `.ddm-send-<name>` beside its final name, which it takes only once whole (a cloud app never
//! uploads half a file under the real name), never over a file there; or moved, at once when
//! the folder is on the same drive. The disk's free space is looked at first.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use mdm_tools::convert::ConvertError;

/// Why a file couldn't be put there, in words for its log.
#[derive(Debug, PartialEq)]
pub enum CopyError {
    NoSpace,
    Stopped,
    Failed(String),
}

impl CopyError {
    pub fn words(&self) -> String {
        match self {
            // i18n: why a file couldn't be sent to a folder or converted: the disk is full
            CopyError::NoSpace => crate::i18n::t("Not enough free space on the disk").to_owned(),
            // i18n: a file's sending or conversion was stopped by the user
            CopyError::Stopped => crate::i18n::t("Stopped").to_owned(),
            CopyError::Failed(e) => e.clone(),
        }
    }
}

fn io(e: std::io::Error) -> CopyError {
    match ConvertError::from(e) {
        ConvertError::NoSpace => CopyError::NoSpace,
        other => CopyError::Failed(other.to_string()),
    }
}

/// Put `src` into `dir` (copied, or `moving` it): its new path. `progress` gets 0.0 to 1.0.
pub fn put(
    src: &Path,
    dir: &Path,
    moving: bool,
    progress: &dyn Fn(f32),
    stop: &AtomicBool,
) -> Result<PathBuf, CopyError> {
    std::fs::create_dir_all(dir).map_err(io)?;
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| CopyError::Failed("no file name".into()))?;
    // Already there: nothing to do.
    if src.parent() == Some(dir) {
        return Ok(src.to_owned());
    }
    // The same drive: renamed in place, at once (never over a file there).
    if moving {
        for n in 1..1000 {
            let to = numbered(dir, &name, n);
            if to.exists() {
                continue;
            }
            if std::fs::rename(src, &to).is_ok() {
                progress(1.0);
                return Ok(to);
            }
            break;
        }
    }
    let size = std::fs::metadata(src).map_err(io)?.len();
    if let Some(vol) = mdm_engine::disk::volume_of(dir)
        && vol.free < size + (16 << 20)
    {
        return Err(CopyError::NoSpace);
    }
    let temp = dir.join(format!(".ddm-send-{name}"));
    let copied = copy_file(src, &temp, size, progress, stop);
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    let to = mdm_tools::convert::place(&temp, dir, &name).map_err(|e| match e {
        ConvertError::NoSpace => CopyError::NoSpace,
        other => CopyError::Failed(other.to_string()),
    })?;
    if moving {
        let _ = std::fs::remove_file(src);
    }
    Ok(to)
}

/// `name` in `dir`, numbered from the second (`clip (2).mp4`).
fn numbered(dir: &Path, name: &str, n: u32) -> PathBuf {
    if n == 1 {
        return dir.join(name);
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    match p.extension() {
        Some(e) => dir.join(format!("{stem} ({n}).{}", e.to_string_lossy())),
        None => dir.join(format!("{stem} ({n})")),
    }
}

fn copy_file(
    src: &Path,
    to: &Path,
    size: u64,
    progress: &dyn Fn(f32),
    stop: &AtomicBool,
) -> Result<(), CopyError> {
    let mut from = std::fs::File::open(src).map_err(io)?;
    let mut out = std::fs::File::create(to).map_err(io)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(CopyError::Stopped);
        }
        let n = from.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(io)?;
        done += n as u64;
        progress((done as f64 / size.max(1) as f64).min(1.0) as f32);
    }
    out.sync_all().map_err(io)?;
    if let Ok(meta) = std::fs::metadata(src)
        && let Ok(t) = meta.modified()
    {
        let _ = out.set_modified(t);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_beside_never_over_and_moved() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("clip.mp4");
        std::fs::write(&src, vec![7u8; 3 << 20]).unwrap();
        let cloud = t.path().join("OneDrive");
        let stop = AtomicBool::new(false);
        let seen = std::sync::Mutex::new(Vec::new());
        let to = put(
            &src,
            &cloud,
            false,
            &|f| seen.lock().unwrap().push(f),
            &stop,
        )
        .unwrap();
        assert_eq!(to, cloud.join("clip.mp4"));
        assert_eq!(std::fs::read(&to).unwrap().len(), 3 << 20);
        assert!(src.exists(), "a copy");
        assert_eq!(*seen.lock().unwrap().last().unwrap(), 1.0);
        // Again: beside the first, never over it; no temporary file left.
        let again = put(&src, &cloud, false, &|_| {}, &stop).unwrap();
        assert_eq!(again, cloud.join("clip (2).mp4"));
        let names: Vec<String> = std::fs::read_dir(&cloud)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(!names.iter().any(|n| n.starts_with(".ddm-")), "{names:?}");
        // Moved: the original is gone.
        let moved = put(&src, &cloud, true, &|_| {}, &stop).unwrap();
        assert_eq!(moved, cloud.join("clip (3).mp4"));
        assert!(!src.exists());
    }

    #[test]
    fn a_stop_leaves_nothing() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("big.bin");
        std::fs::write(&src, vec![1u8; 4 << 20]).unwrap();
        let dir = t.path().join("to");
        let stop = AtomicBool::new(false);
        let r = put(
            &src,
            &dir,
            false,
            &|f| {
                if f > 0.2 {
                    stop.store(true, Ordering::Relaxed);
                }
            },
            &stop,
        );
        assert_eq!(r, Err(CopyError::Stopped));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        assert!(src.exists());
    }
}
