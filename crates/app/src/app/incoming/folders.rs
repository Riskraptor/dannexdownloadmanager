//! Where a program or an assistant may put a download: inside the download folders only.

use super::*;

impl App {
    /// The folders downloads go to: DDM's downloads folder, the categories' own, the custom
    /// categories'.
    pub(super) fn download_folders(&self) -> Vec<PathBuf> {
        let mut roots = vec![self.downloads.clone()];
        roots.extend(
            self.settings
                .category_dirs
                .iter()
                .map(|(_, d)| PathBuf::from(d)),
        );
        roots.extend(
            self.settings
                .custom_categories
                .iter()
                .filter_map(|c| c.folder.as_deref().map(PathBuf::from)),
        );
        roots
    }
}

/// Whether folder `dir` is one of the download folders `roots` or inside one. `..` never counts,
/// and letter case doesn't on Windows and macOS.
pub(super) fn within_folders(dir: &std::path::Path, roots: &[PathBuf]) -> bool {
    use std::path::Component;
    !dir.components().any(|c| matches!(c, Component::ParentDir))
        && roots
            .iter()
            .filter(|r| r.is_absolute())
            .any(|r| folder_within(dir, r))
}

/// An AI assistant's command (`Command::assistant`) keeps the folder it names only inside the
/// download folders, as an aria2 program's does: an assistant acts on what it reads, and a page
/// must not choose where on this computer a file goes. Its download goes to DDM's own folder for
/// it otherwise.
pub(super) fn keep_to_folders(cmd: &mut ipc::Command, roots: &[PathBuf]) {
    if let Some(dir) = cmd.dir.take() {
        if within_folders(std::path::Path::new(dir.trim()), roots) {
            cmd.dir = Some(dir);
        } else {
            tracing::info!("an assistant's folder is outside the download folders: not used");
        }
    }
}

/// Whether `dir` is `root` or inside it, component by component (`C:\Downloads2` is not inside
/// `C:\Downloads`), letter case aside where the file system ignores it.
pub(super) fn folder_within(dir: &std::path::Path, root: &std::path::Path) -> bool {
    let fold = |p: &std::path::Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, std::path::Component::CurDir))
            .map(|c| {
                let s = c.as_os_str().to_string_lossy().into_owned();
                if cfg!(any(windows, target_os = "macos")) {
                    s.to_lowercase()
                } else {
                    s
                }
            })
            .collect()
    };
    let (d, r) = (fold(dir), fold(root));
    !r.is_empty() && d.len() >= r.len() && d[..r.len()] == r[..]
}
