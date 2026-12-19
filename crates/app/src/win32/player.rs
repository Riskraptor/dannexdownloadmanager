//! The Dannex Player's window (another program, mpv): its pipe for DDM's messages, and DDM's own
//! icon on its title bar and taskbar button.

use super::*;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

/// The player's JSON IPC pipe (`--input-ipc-server=\\.\pipe\…`), opened as a client. Fails while
/// the player hasn't made it yet (the caller tries again). Inside the runtime.
pub fn player_pipe(path: &str) -> std::io::Result<PlayerPipe> {
    ClientOptions::new().open(path).map(PlayerPipe)
}

/// DDM's end of the player's pipe. The player answers a command done beside the others
/// (`"async": true`) with an empty message first, which a pipe gives its reader as a read of
/// nothing: what a closed pipe looks like everywhere else. DDM then took the player for gone and
/// ended it, its film on the screen. Here a read of nothing is the end only when the pipe is.
pub struct PlayerPipe(NamedPipeClient);

impl PlayerPipe {
    fn ended(&self) -> bool {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the pipe's handle, open as long as `self`; the call is given nothing to write to.
        let there = unsafe {
            windows_sys::Win32::System::Pipes::PeekNamedPipe(
                self.0.as_raw_handle() as _,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        there == 0
    }
}

impl AsyncRead for PlayerPipe {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        loop {
            std::task::ready!(Pin::new(&mut self.0).poll_read(cx, buf))?;
            if buf.filled().len() > before || buf.remaining() == 0 || self.ended() {
                return Poll::Ready(Ok(()));
            }
        }
    }
}

impl AsyncWrite for PlayerPipe {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

struct Visible {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn visible_cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow, IsWindowVisible};
    // SAFETY: lparam is the &mut Visible passed to EnumWindows below, alive for the call.
    let v = unsafe { &mut *(lparam as *mut Visible) };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // Its own top-level window: visible, owned by nobody (not a tooltip or a menu).
    if pid == v.pid
        && unsafe { IsWindowVisible(hwnd) } != 0
        && unsafe { GetWindow(hwnd, GW_OWNER) }.is_null()
    {
        v.found = hwnd;
        return 0;
    }
    1
}

/// Give the player's window (process `pid`) DDM's icon, drawn for its title bar and taskbar button
/// at its display's scale: it is "Dannex Player", not another program. False while it has no
/// window yet (the caller tries again).
pub fn brand_player_window(pid: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETICON,
    };
    let mut v = Visible {
        pid,
        found: std::ptr::null_mut(),
    };
    // SAFETY: the callback reads `v` only during the call.
    unsafe { EnumWindows(Some(visible_cb), &mut v as *mut Visible as LPARAM) };
    if v.found.is_null() {
        return false;
    }
    let (small, big) = window_icons(v.found);
    // SAFETY: icons DDM keeps for its life (`window_icon`), sent to a window that may belong to a
    // busy process: never waited on for long.
    unsafe {
        let mut out = 0usize;
        if big != 0 {
            SendMessageTimeoutW(
                v.found,
                WM_SETICON,
                ICON_BIG as usize,
                big,
                SMTO_ABORTIFHUNG,
                500,
                &mut out,
            );
        }
        if small != 0 {
            SendMessageTimeoutW(
                v.found,
                WM_SETICON,
                ICON_SMALL as usize,
                small,
                SMTO_ABORTIFHUNG,
                500,
                &mut out,
            );
        }
    }
    true
}

/// Hide folder `path` in Explorer (Watch now's temporary folder, `.ddm-watch`).
pub fn hide_folder(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a NUL-terminated path for the call's duration.
    unsafe {
        let attrs = GetFileAttributesW(wide.as_ptr());
        if attrs != INVALID_FILE_ATTRIBUTES && attrs & FILE_ATTRIBUTE_HIDDEN == 0 {
            SetFileAttributesW(wide.as_ptr(), attrs | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::ServerOptions;

    /// As the player does: an empty message while DDM waits for its next words, then those words,
    /// and the end only when it closes. (Read as any pipe, the empty message ended it: the player
    /// was closed five seconds after a film with subtitle files had started.)
    #[tokio::test]
    async fn an_empty_message_is_not_the_end_of_the_players_pipe() {
        let path = crate::app::player::ipc::new_path();
        let mut player = ServerOptions::new().create(&path).unwrap();
        let mut lines = BufReader::new(player_pipe(&path).unwrap()).lines();
        player.connect().await.unwrap();
        let heard = tokio::spawn(async move {
            let mut heard = Vec::new();
            while let Some(line) = lines.next_line().await.unwrap() {
                heard.push(line);
            }
            heard
        });
        for words in ["one", "two"] {
            // Waiting for more by then: only then does an empty message reach a reader.
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!heard.is_finished(), "it took the player for gone");
            empty_message(&player);
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!heard.is_finished(), "it took the player for gone");
            player
                .write_all(format!("{words}\n").as_bytes())
                .await
                .unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(player);
        let heard = tokio::time::timeout(Duration::from_secs(5), heard).await;
        assert_eq!(heard.expect("its end is heard").unwrap(), ["one", "two"]);
    }

    /// tokio's own write leaves an empty one out; the player's doesn't.
    fn empty_message(pipe: &tokio::net::windows::named_pipe::NamedPipeServer) {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
        use windows_sys::Win32::System::Threading::CreateEventW;
        let mut at = OVERLAPPED::default();
        let mut written = 0;
        // SAFETY: an event of its own, closed below.
        let done = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        assert!(!done.is_null());
        // The event's lowest bit keeps the write's end from tokio's completion port, which would
        // take `at` for a write of its own.
        at.hEvent = done.map_addr(|a| a | 1);
        // SAFETY: the pipe's handle and what the calls write to live until the write is done
        // (waited for here).
        unsafe {
            let h = pipe.as_raw_handle() as _;
            windows_sys::Win32::Storage::FileSystem::WriteFile(
                h,
                [].as_ptr(),
                0,
                std::ptr::null_mut(),
                &mut at,
            );
            assert_ne!(GetOverlappedResult(h, &at, &mut written, 1), 0);
            windows_sys::Win32::Foundation::CloseHandle(done);
        }
    }
}
