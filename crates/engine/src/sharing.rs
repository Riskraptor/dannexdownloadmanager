//! What this DDM's running downloads can give another computer's DDM (LAN Boost): each one
//! registers its file while its connections run, and [`of`] finds it by the file's path (the
//! one the download list knows): its size, addresses and validators, the parts of it on the disk
//! that its main server sent ([`Running::held`]: what other servers sent isn't passed on before
//! the end has checked it), and those bytes, read through the download's own file handle.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use url::Url;

/// What a running download says of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The address the user gave, and where its bytes come from.
    pub url: Url,
    pub final_url: Url,
    pub size: u64,
    /// Its main server's validators, when it sent them.
    pub etag: Option<String>,
    pub modified: Option<String>,
}

/// A running download, as another DDM may read it.
pub trait Running: Send + Sync {
    fn facts(&self) -> Facts;
    /// The ranges `[from, to)` written to the disk from its main server, in order, merged.
    fn held(&self) -> Vec<(u64, u64)>;
    /// The ranges its connections are fetching now (each one's part, from where it is).
    fn coming(&self) -> Vec<(u64, u64)> {
        Vec::new()
    }
    /// `len` bytes at `at` of its part file (inside [`Running::held`]).
    fn read(&self, at: u64, len: usize) -> std::io::Result<Vec<u8>>;
}

type Table = HashMap<PathBuf, Weak<dyn Running>>;

static RUNNING: Mutex<Option<Table>> = Mutex::new(None);

/// The running download saving to `file`.
pub fn of(file: &Path) -> Option<Arc<dyn Running>> {
    RUNNING.lock().unwrap().as_ref()?.get(file)?.upgrade()
}

/// `file`'s download is `running` until the returned guard is dropped.
pub(crate) fn offer(file: &Path, running: Weak<dyn Running>) -> Offered {
    RUNNING
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(file.to_owned(), running.clone());
    Offered(file.to_owned(), running)
}

pub(crate) struct Offered(PathBuf, Weak<dyn Running>);

impl Drop for Offered {
    fn drop(&mut self) {
        if let Some(t) = RUNNING.lock().unwrap().as_mut()
            // Only its own entry: a round after it (a repair's) may have taken the path.
            && t.get(&self.0).is_some_and(|w| w.ptr_eq(&self.1))
        {
            t.remove(&self.0);
        }
    }
}

/// `held` minus `taken` (both `[from, to)`, in order, merged).
pub fn minus(held: &[(u64, u64)], taken: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for &(a, b) in held {
        let mut from = a;
        for &(x, y) in taken {
            if y <= from || x >= b {
                continue;
            }
            if x > from {
                out.push((from, x));
            }
            from = from.max(y);
            if from >= b {
                break;
            }
        }
        if from < b {
            out.push((from, b));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Vec<(u64, u64)>);

    impl Running for Fixed {
        fn facts(&self) -> Facts {
            Facts {
                url: "http://a.test/f".parse().unwrap(),
                final_url: "http://a.test/f".parse().unwrap(),
                size: 100,
                etag: None,
                modified: None,
            }
        }
        fn held(&self) -> Vec<(u64, u64)> {
            self.0.clone()
        }
        fn read(&self, _: u64, len: usize) -> std::io::Result<Vec<u8>> {
            Ok(vec![0; len])
        }
    }

    #[test]
    fn found_while_its_guard_lives() {
        let path = Path::new("C:/Downloads/sharing-test.bin");
        let r: Arc<dyn Running> = Arc::new(Fixed(vec![(0, 10)]));
        let g = offer(path, Arc::downgrade(&r));
        assert_eq!(of(path).unwrap().held(), vec![(0, 10)]);
        // A later round takes the path; the first one's guard leaves it.
        let r2: Arc<dyn Running> = Arc::new(Fixed(vec![(0, 20)]));
        let g2 = offer(path, Arc::downgrade(&r2));
        drop(g);
        assert_eq!(of(path).unwrap().held(), vec![(0, 20)]);
        drop(g2);
        assert!(of(path).is_none());
    }

    #[test]
    fn what_others_sent_is_taken_out() {
        assert_eq!(
            minus(&[(0, 100), (200, 300)], &[(10, 20), (90, 210), (250, 400)]),
            vec![(0, 10), (20, 90), (210, 250)]
        );
        assert_eq!(minus(&[(0, 10)], &[]), vec![(0, 10)]);
        assert!(minus(&[(0, 10)], &[(0, 10)]).is_empty());
    }
}
