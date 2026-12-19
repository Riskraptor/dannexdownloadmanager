//! The screens' room, for what DDM places itself (its menus turn back at an edge):
//! `win32::work_area`'s counterpart.

/// Linux: the room on the monitor around a point (X11's pixels) as left, top, right, bottom: the
/// monitor without the desktop's panels, where the window manager says where they are
/// (`_NET_WORKAREA`, one for all the monitors together). None on Wayland, which tells no program
/// where its windows are, and without an answer.
#[cfg(target_os = "linux")]
pub fn work_area(x: i32, y: i32) -> Option<[i32; 4]> {
    if super::on_wayland() || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return None;
    }
    // A menu asks in every frame it is open: the screens are looked at every two seconds at most.
    static SAID: std::sync::Mutex<Option<(std::time::Instant, Option<linux::Screens>)>> =
        std::sync::Mutex::new(None);
    let mut said = SAID.lock().ok()?;
    if said
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() >= std::time::Duration::from_secs(2))
    {
        *said = Some((std::time::Instant::now(), linux::ask()));
    }
    let (_, screens) = said.as_ref()?;
    let (monitors, work) = screens.as_ref()?;
    room_at(monitors, *work, x, y)
}

/// macOS: the same in the system's points, from the top left of the first screen.
#[cfg(target_os = "macos")]
pub fn work_area(x: i32, y: i32) -> Option<[i32; 4]> {
    use objc2_app_kit::NSScreen;
    let screens = NSScreen::screens(objc2::MainThreadMarker::new()?);
    // AppKit counts from the bottom left of the first screen.
    let height = screens.firstObject()?.frame().size.height;
    let of = |r: objc2_foundation::NSRect| {
        [
            r.origin.x as i32,
            (height - r.origin.y - r.size.height) as i32,
            (r.origin.x + r.size.width) as i32,
            (height - r.origin.y) as i32,
        ]
    };
    let all: Vec<([i32; 4], [i32; 4])> = screens
        .iter()
        .map(|s| (of(s.frame()), of(s.visibleFrame())))
        .collect();
    let monitors: Vec<[i32; 4]> = all.iter().map(|(whole, _)| *whole).collect();
    let on = room_at(&monitors, None, x, y)?;
    all.iter()
        .find(|(whole, _)| *whole == on)
        .map(|(_, room)| *room)
}

/// The room around a point: the monitor it is on (the nearest one, off them all), less what
/// `work` leaves out of it.
fn room_at(monitors: &[[i32; 4]], work: Option<[i32; 4]>, x: i32, y: i32) -> Option<[i32; 4]> {
    let away = |m: &[i32; 4]| {
        let (dx, dy) = (
            (m[0] - x).max(x - (m[2] - 1)).max(0),
            (m[1] - y).max(y - (m[3] - 1)).max(0),
        );
        i64::from(dx).pow(2) + i64::from(dy).pow(2)
    };
    let m = *monitors.iter().min_by_key(|m| away(m))?;
    let Some(w) = work else { return Some(m) };
    let both = [
        m[0].max(w[0]),
        m[1].max(w[1]),
        m[2].min(w[2]),
        m[3].min(w[3]),
    ];
    // A window manager that only knows of one monitor's room.
    Some(if both[0] < both[2] && both[1] < both[3] {
        both
    } else {
        m
    })
}

#[cfg(target_os = "linux")]
mod linux {
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    use x11rb::rust_connection::RustConnection;

    /// Every monitor, and the desktop's room over all of them.
    pub(super) type Screens = (Vec<[i32; 4]>, Option<[i32; 4]>);
    type Answer = Result<Screens, Box<dyn std::error::Error>>;

    /// Asked over a connection kept for the next time.
    pub(super) fn ask() -> Option<Screens> {
        static KEPT: std::sync::Mutex<Option<(RustConnection, usize)>> =
            std::sync::Mutex::new(None);
        let mut kept = KEPT.lock().ok()?;
        if kept.is_none() {
            *kept = RustConnection::connect(None).ok();
        }
        let (conn, screen) = kept.as_ref()?;
        match look(conn, *screen) {
            Ok(found) => Some(found),
            Err(e) => {
                tracing::debug!("the screens' room isn't known: {e}");
                *kept = None;
                None
            }
        }
    }

    fn look(conn: &RustConnection, screen: usize) -> Answer {
        let s = conn.setup().roots.get(screen).ok_or("no such screen")?;
        let root = s.root;
        let whole = [
            0,
            0,
            i32::from(s.width_in_pixels),
            i32::from(s.height_in_pixels),
        ];
        let monitors = conn
            .randr_get_monitors(root, true)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                r.monitors
                    .iter()
                    .map(|m| {
                        let (x, y) = (i32::from(m.x), i32::from(m.y));
                        [x, y, x + i32::from(m.width), y + i32::from(m.height)]
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| vec![whole]);
        let numbers = |name: &[u8], n: u32| -> Result<Vec<u32>, Box<dyn std::error::Error>> {
            let atom = conn.intern_atom(true, name)?.reply()?.atom;
            if atom == x11rb::NONE {
                return Ok(Vec::new());
            }
            let got = conn
                .get_property(false, root, atom, AtomEnum::CARDINAL, 0, n)?
                .reply()?;
            Ok(got.value32().map(Iterator::collect).unwrap_or_default())
        };
        // Four numbers for each desktop: the current one's.
        let desktop = numbers(b"_NET_CURRENT_DESKTOP", 1)?
            .first()
            .map_or(0, |d| *d as usize);
        let all = numbers(b"_NET_WORKAREA", 4 * 64)?;
        let work = all
            .chunks_exact(4)
            .nth(desktop)
            .or_else(|| all.chunks_exact(4).next())
            .map(|w| {
                let n = |k: usize| w[k] as i32;
                [n(0), n(1), n(0) + n(2), n(1) + n(3)]
            })
            .filter(|w| w[0] < w[2] && w[1] < w[3]);
        Ok((monitors, work))
    }
}

#[cfg(test)]
mod tests {
    use super::room_at;

    #[test]
    fn the_room_is_the_monitor_s_without_the_panels() {
        let two = [[0, 0, 1920, 1080], [1920, 0, 4480, 1440]];
        let work = Some([0, 32, 4480, 1400]);
        assert_eq!(room_at(&two, work, 10, 10), Some([0, 32, 1920, 1080]));
        assert_eq!(room_at(&two, work, 1920, 900), Some([1920, 32, 4480, 1400]));
        assert_eq!(room_at(&two, None, 5000, 10), Some(two[1]), "the nearest");
        // A room that has nothing of this monitor is none of its.
        assert_eq!(
            room_at(&two, Some([0, 0, 1920, 1050]), 3000, 10),
            Some(two[1])
        );
        assert_eq!(room_at(&[], None, 0, 0), None);
    }
}
