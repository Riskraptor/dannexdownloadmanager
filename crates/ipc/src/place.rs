//! Where this copy of DDM runs from: a folder that will be gone once it quits is no place to
//! point the browsers at. A program started from inside a zip runs from the temporary folder the
//! archiver unpacked it to; a Mac app from its disk image, or from the copy macOS makes of an app
//! opened where it was downloaded. Browsers told of such a copy find nothing there later, also
//! when an installed DDM had been the one they started.

use std::path::{Path, PathBuf};

/// Why this copy's folder won't last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passing {
    /// A temporary folder: opened inside its zip.
    Temporary,
    /// macOS: the disk image, or the system's passing copy of an app not moved to Applications.
    DiskImage,
}

/// Whether this program runs from a folder that won't last. Asked once per run and kept.
pub fn passing() -> Option<Passing> {
    static PASSING: std::sync::OnceLock<Option<Passing>> = std::sync::OnceLock::new();
    super::once(&PASSING, || {
        // An AppImage's programs sit in a mount under the temporary folder: its own file says
        // where it is kept.
        let program = std::env::var_os("APPIMAGE")
            .filter(|i| cfg!(target_os = "linux") && !i.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok())?;
        let mut temps = vec![std::env::temp_dir()];
        if cfg!(unix) {
            temps.extend(["/tmp", "/var/tmp"].map(PathBuf::from));
        }
        // As the disk spells them: Windows often gives the temporary folder by its short name
        // (C:\Users\SOMEON~1\...), macOS by a link.
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let temps: Vec<PathBuf> = temps.iter().map(|t| real(t)).collect();
        let image = cfg!(target_os = "macos")
            && disk_image(&program).is_some_and(|i| i.join("Applications").is_symlink());
        passing_at(&real(&program), &temps, image)
    })
}

/// The volume `program` is on (macOS: `/Volumes/<name>`): DDM's own disk image has a link to
/// Applications beside the app, which another disk wouldn't.
fn disk_image(program: &Path) -> Option<PathBuf> {
    let mut parts = program.strip_prefix("/Volumes").ok()?.components();
    Some(Path::new("/Volumes").join(parts.next()?))
}

/// [`passing`] for a program at `program`, the temporary folders `temps`, and whether it is on
/// DDM's disk image.
fn passing_at(program: &Path, temps: &[PathBuf], image: bool) -> Option<Passing> {
    // macOS opens a downloaded app that wasn't moved yet from a folder of its own making.
    if image
        || program
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Some(Passing::DiskImage);
    }
    let folder = program.parent()?;
    // GNOME's archiver unpacks beside the person's other caches, in a hidden folder.
    let archiver = folder
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with(".fr-"));
    (archiver || temps.iter().any(|t| within(folder, t))).then_some(Passing::Temporary)
}

/// `folder` is `dir` or in it, letter case aside on Windows.
fn within(folder: &Path, dir: &Path) -> bool {
    if cfg!(windows) {
        let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        low(folder).starts_with(low(dir))
    } else {
        folder.starts_with(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn a_program_inside_a_zip_is_passing_on_windows() {
        let temps = [PathBuf::from(r"\\?\C:\Users\Ann\AppData\Local\Temp")];
        let at = |p: &str| passing_at(Path::new(p), &temps, false);
        for zip in [
            r"\\?\C:\Users\Ann\AppData\Local\Temp\Temp1_ddm.zip\dannexdownloadmanager.exe",
            r"\\?\c:\users\ann\appdata\local\temp\7zO4C3\dannexdownloadmanager.exe",
        ] {
            assert_eq!(at(zip), Some(Passing::Temporary), "{zip}");
        }
        for kept in [
            r"\\?\C:\Users\Ann\AppData\Local\Programs\Dannex Download Manager\dannexdownloadmanager.exe",
            r"\\?\D:\Tools\Temp\dannexdownloadmanager.exe",
            r"\\?\C:\Users\Ann\AppData\Local\Temporary things\dannexdownloadmanager.exe",
        ] {
            assert_eq!(at(kept), None, "{kept}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn a_program_in_an_archiver_s_folder_or_a_disk_image_is_passing() {
        let temps = ["/tmp", "/private/var/folders/x/T"].map(PathBuf::from);
        let at = |p: &str, image| passing_at(Path::new(p), &temps, image);
        for zip in [
            "/tmp/ark-Xy12/ddm/dannexdownloadmanager",
            "/private/var/folders/x/T/z/dannexdownloadmanager",
            "/home/ann/.cache/.fr-a1B2/ddm/dannexdownloadmanager",
        ] {
            assert_eq!(at(zip, false), Some(Passing::Temporary), "{zip}");
        }
        let app = "Dannex Download Manager.app/Contents/MacOS/dannexdownloadmanager";
        let moved = format!("/private/var/folders/x/d/AppTranslocation/1-2/d/{app}");
        assert_eq!(at(&moved, false), Some(Passing::DiskImage));
        let image = format!("/Volumes/Dannex Download Manager/{app}");
        assert_eq!(at(&image, true), Some(Passing::DiskImage));
        // Another disk's folder, and an installed copy.
        assert_eq!(at(&format!("/Volumes/Work/{app}"), false), None);
        assert_eq!(at(&format!("/Applications/{app}"), false), None);
        assert_eq!(at("/opt/ddm/dannexdownloadmanager", false), None);
    }

    #[test]
    fn the_volume_of_a_program() {
        let image = disk_image(Path::new("/Volumes/Dannex/DDM.app/Contents/MacOS/ddm"));
        assert_eq!(image, Some(PathBuf::from("/Volumes/Dannex")));
        assert_eq!(disk_image(Path::new("/Applications/DDM.app/ddm")), None);
    }
}
