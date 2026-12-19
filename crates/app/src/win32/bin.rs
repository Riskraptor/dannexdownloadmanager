//! The Recycle Bin: whether a drive has one that takes a file, and sending a file there, only
//! there. Windows' silent delete removes a file for good, and answers that all went well, when
//! the drive has no bin (a USB stick, a network folder), when the bin is turned off, and when the
//! file is too big for it: each is found out before anything is deleted.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::UI::Shell::{
    IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
};
use windows_core::{HRESULT, PCWSTR, Ref};

use super::registry::reg_dword_in;

/// The largest file, in bytes, that the bin of `file`'s drive takes; None when it has none. From
/// the drive's kind and size and the bin's own settings, because the shell can't be asked: it
/// announces a file too big for the bin as one that goes there, then deletes it for good.
pub fn bin_room(file: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const DRIVE_FIXED: u32 = 3;
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    const BINS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";
    let path = std::path::absolute(file).ok()?;
    // A network path has no bin, and its server isn't asked.
    let Some(Component::Prefix(p)) = path.components().next() else {
        return None;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = p.kind() else {
        return None;
    };
    // The letter's own kind first: a mapped network drive is told here, before anything below
    // looks along the path, which would ask its server.
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: `root` is a NUL-terminated string, alive for the call.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return None;
    }
    // The volume the file is on: the drive's, or one mounted in a folder of it.
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut mount = [0u16; 1024];
    // SAFETY: a NUL-terminated path, and a buffer whose length is given in characters.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) } == 0 {
        return None;
    }
    // SAFETY: `mount` was filled above and ends in a NUL.
    if unsafe { GetDriveTypeW(mount.as_ptr()) } != DRIVE_FIXED {
        return None;
    }
    let mut volume = [0u16; 64];
    // SAFETY: as for `mount`.
    let named = unsafe {
        GetVolumeNameForVolumeMountPointW(mount.as_ptr(), volume.as_mut_ptr(), volume.len() as u32)
    } != 0;
    let mut size = 0u64;
    // SAFETY: `mount` ends in a NUL; one number out, the others not asked for.
    let sized = unsafe {
        GetDiskFreeSpaceExW(
            mount.as_ptr(),
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
        )
    } != 0;
    // `\\?\Volume{guid}\`: the bin's settings are kept under that `{guid}`. A letter without one
    // (`subst`) has no bin.
    let volume = String::from_utf16_lossy(&volume);
    let guid = match (named, volume.find('{'), volume.find('}')) {
        (true, Some(start), Some(end)) if start < end => &volume[start..=end],
        _ => return None,
    };
    let own = |name| reg_dword_in(HKEY_CURRENT_USER, &format!("{BINS}\\{guid}"), name);
    let policy = |name| {
        reg_dword_in(HKEY_CURRENT_USER, POLICY, name)
            .or_else(|| reg_dword_in(HKEY_LOCAL_MACHINE, POLICY, name))
    };
    BinSettings {
        off: own("NukeOnDelete") == Some(1) || policy("NoRecycleFiles") == Some(1),
        percent: policy("RecycleBinSize"),
        megabytes: own("MaxCapacity"),
        drive: sized.then_some(size),
    }
    .room()
}

/// A drive's Recycle Bin as its settings say it.
#[derive(Clone, Copy, Debug, Default)]
struct BinSettings {
    /// "Don't move files to the Recycle Bin", the drive's own or the computer's policy.
    off: bool,
    /// The policy's largest size, in percent of the drive.
    percent: Option<u32>,
    /// The drive's own "Custom size", in MB.
    megabytes: Option<u32>,
    /// The drive's size.
    drive: Option<u64>,
}

impl BinSettings {
    /// The largest file it is trusted to take, in bytes; None: none. Less than the size that is
    /// set, as a file near it is the one a rounding would lose: told that it goes for good, the
    /// person can still say No. A bin nobody has set up has Windows' own starting size, about a
    /// tenth of the drive's first 40 GB and a twentieth of the rest. A drive whose size isn't
    /// known leaves it to the shell, whose answer [`recycle`] checks.
    fn room(self) -> Option<u64> {
        const MB: u64 = 1 << 20;
        const FIRST: u64 = 40 << 30;
        if self.off {
            return None;
        }
        let set = |mb: u32| u64::from(mb) * MB / 10 * 9;
        let Some(drive) = self.drive else {
            return Some(self.megabytes.map_or(u64::MAX, set));
        };
        Some(match (self.percent, self.megabytes) {
            (Some(p), _) => drive / 100 * u64::from(p.min(100)) / 10 * 9,
            (None, Some(mb)) => set(mb),
            (None, None) => (drive.min(FIRST) / 10 + drive.saturating_sub(FIRST) / 20) / 5 * 4,
        })
    }
}

/// Send `file` to the Recycle Bin, without a question, a progress window or an error box. True
/// when it went; false when Windows would have deleted it for good: that delete is never
/// started, and the file stays. Three checks, so that none of them alone decides: the bin's
/// settings before ([`bin_room`]); the shell, which says of each delete whether it goes to the
/// bin ([`OnlyToTheBin`]); and after it, whether the bin has the file. On a thread of its own,
/// with COM as the shell's file operations ask for it, whatever the caller's has.
pub fn recycle(file: &Path) -> std::io::Result<bool> {
    let path = std::path::absolute(file)?;
    let size = std::fs::metadata(&path)?.len();
    if !bin_room(&path).is_some_and(|room| size <= room) {
        return Ok(false);
    }
    let refused = Arc::new(AtomicBool::new(false));
    let lost = Arc::new(AtomicBool::new(false));
    let sink = OnlyToTheBin {
        refused: refused.clone(),
        lost: lost.clone(),
    };
    let done = std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("recycle".into())
            .spawn_scoped(s, || to_the_bin(&path, sink))?
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("the Recycle Bin's thread failed")))
    });
    let there = path.exists();
    if refused.load(Ordering::SeqCst) && there {
        return Ok(false);
    }
    if lost.load(Ordering::SeqCst) && !there {
        // i18n: after "{file} could not be deleted from the disk: ": the file was meant for the Recycle Bin, but Windows erased it: it can't be restored
        let why =
            crate::i18n::t("Windows deleted it for good instead of putting it in the Recycle Bin");
        return Err(std::io::Error::other(why.to_owned()));
    }
    done?;
    Ok(!there)
}

/// [`recycle`]'s work, on its thread.
fn to_the_bin(path: &Path, sink: OnlyToTheBin) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FileOperation,
        IFileOperation, SHCreateItemFromParsingName,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let perform = || -> windows_core::Result<()> {
        // SAFETY: COM objects made and used on this thread only, within its apartment; `wide` is
        // a NUL-terminated path, alive through the calls.
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT)?;
            let sink: IFileOperationProgressSink = sink.into();
            let told = op.Advise(&sink)?;
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)?;
            let done = op
                .DeleteItem(&item, None)
                .and_then(|()| op.PerformOperations());
            let _ = op.Unadvise(told);
            done
        }
    };
    // SAFETY: COM for this thread alone, closed below once `perform` has dropped every object.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(std::io::Error::from)?;
    let done = perform().map_err(std::io::Error::from);
    // SAFETY: the other half of the call above, on the same thread.
    unsafe { CoUninitialize() };
    done
}

/// What the shell tells of a delete while it runs: one that wouldn't go to the bin is stopped
/// before it starts (`refused`), and one the bin doesn't have afterwards is noted (`lost`).
#[windows_core::implement(IFileOperationProgressSink)]
struct OnlyToTheBin {
    refused: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
}

/// Whether the flags the shell gives a delete say that it goes to the bin.
fn goes_to_the_bin(flags: u32) -> bool {
    use windows::Win32::UI::Shell::TSF_DELETE_RECYCLE_IF_POSSIBLE;
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0
}

/// Every step is let through but a delete for good.
impl IFileOperationProgressSink_Impl for OnlyToTheBin_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows_core::Result<()> {
        if goes_to_the_bin(flags) {
            return Ok(());
        }
        self.refused.store(true, Ordering::SeqCst);
        Err(windows::Win32::Foundation::E_ABORT.into())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        result: HRESULT,
        in_the_bin: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        // A delete to the bin names the file's new place there, one for good names none; the
        // result is the same for both.
        if result.is_ok() && in_the_bin.is_null() {
            self.lost.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
    fn StartOperations(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    /// The bin takes what its settings say, with something to spare; turned off, nothing.
    #[test]
    fn its_settings_say_what_it_takes() {
        let drive = BinSettings {
            drive: Some(100 * GB),
            ..Default::default()
        };
        // Never set up: 4 GB for the first 40, 3 GB for the other 60, less a fifth.
        let room = drive.room().unwrap();
        assert!((5 * GB..6 * GB).contains(&room), "{room}");
        let set = BinSettings {
            megabytes: Some(1000),
            ..drive
        };
        assert_eq!(set.room(), Some(943_718_400));
        let policy = BinSettings {
            percent: Some(10),
            ..set
        };
        assert_eq!(policy.room().map(|r| r / GB), Some(9));
        assert_eq!(BinSettings { off: true, ..set }.room(), None);
        assert_eq!(BinSettings::default().room(), Some(u64::MAX));
    }

    /// A network folder has no bin, and its server isn't asked (there is none of that name).
    #[test]
    fn a_network_folder_has_none() {
        let began = std::time::Instant::now();
        assert_eq!(
            bin_room(Path::new(r"\\ddm-no-such-server\share\a.bin")),
            None
        );
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
    }

    /// The flag the shell gives a delete that goes to the bin.
    #[test]
    fn the_shell_says_which_deletes_go_there() {
        assert!(goes_to_the_bin(0x80));
        assert!(!goes_to_the_bin(0));
    }
}
