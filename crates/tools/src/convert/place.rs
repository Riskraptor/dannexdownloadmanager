//! The new file under its name: written as a temporary file beside the original, then given
//! its name only once whole, never over another file.

use std::path::{Path, PathBuf};

use super::ConvertError;

/// The temporary file ffmpeg writes for the final name `name` in `dir`.
pub fn temp_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(".ddm-convert-{name}"))
}

/// Give the whole file `temp` its name `name` in `dir`: `name`, else `name (2)`, `(3)`… never
/// over a file there (a hard link, which fails when the name is taken; a rename where the
/// disk has no hard links, after a look).
pub fn place(temp: &Path, dir: &Path, name: &str) -> Result<PathBuf, ConvertError> {
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 1..1000 {
        let candidate = if n == 1 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({n}){ext}"))
        };
        match std::fs::hard_link(temp, &candidate) {
            Ok(()) => {
                let _ = std::fs::remove_file(temp);
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                if candidate.exists() {
                    continue;
                }
                std::fs::rename(temp, &candidate)?;
                return Ok(candidate);
            }
        }
    }
    Err(ConvertError::Io("no free name for the new file".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placed_beside_never_over_another() {
        let dir = tempfile::tempdir().unwrap();
        let temp = temp_path(dir.path(), "a.mp3");
        assert!(
            temp.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".ddm-")
        );
        std::fs::write(dir.path().join("a.mp3"), b"theirs").unwrap();
        std::fs::write(&temp, b"new").unwrap();
        let p = place(&temp, dir.path(), "a.mp3").unwrap();
        assert_eq!(p, dir.path().join("a (2).mp3"));
        assert_eq!(std::fs::read(dir.path().join("a.mp3")).unwrap(), b"theirs");
        assert_eq!(std::fs::read(&p).unwrap(), b"new");
        assert!(!temp.exists(), "the temporary file is gone");
    }
}
