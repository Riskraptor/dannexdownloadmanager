//! A stream's address that is good only from a moment on: YouTube's look-up says when
//! (`available_at`, some seconds ahead), and a request before then is refused (403 Forbidden).

use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

/// The longest a site is waited for: a later time is a mistake (or this computer's clock was
/// set meanwhile), and the stream is asked for at once.
const LONGEST: Duration = Duration::from_secs(120);

/// How long until `at` (seconds since 1970). None: it has come, or none was said.
pub fn left(at: Option<u64>) -> Option<Duration> {
    let at = UNIX_EPOCH.checked_add(Duration::from_secs(at?))?;
    at.duration_since(SystemTime::now())
        .ok()
        .filter(|d| !d.is_zero() && *d <= LONGEST)
}

/// Wait until `at`, saying so once; false when the download was stopped meanwhile.
pub(super) fn until(at: Option<u64>, label: &str, report: &dyn Report) -> bool {
    let Some(wait) = left(at) else { return true };
    report.note(format!(
        "{label}the site gives the stream out in {} s; waiting for it",
        wait.as_secs_f32().ceil()
    ));
    report.waits(at);
    while let Some(wait) = left(at) {
        if report.stopped() {
            break;
        }
        std::thread::sleep(wait.min(Duration::from_millis(100)));
    }
    report.waits(None);
    !report.stopped()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    #[test]
    fn only_a_moment_soon_to_come_is_waited_for() {
        assert_eq!(left(None), None);
        assert_eq!(left(Some(0)), None);
        assert_eq!(left(Some(now() - 1)), None);
        assert_eq!(left(Some(now() + 3600)), None, "a mistake");
        assert_eq!(left(Some(u64::MAX)), None);
        let soon = left(Some(now() + 10)).unwrap();
        assert!(soon > Duration::from_secs(8) && soon <= Duration::from_secs(10));
    }
}
