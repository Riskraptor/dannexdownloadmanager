//! What a running download's servers are doing, for its progress window ([`of`]): the servers it
//! receives from and each connection's server, looked up by the download's file (unique among
//! running downloads: the engine reserves each name). Only while a download uses more than one
//! server; otherwise nothing, and the window shows what it always did.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Weak};

/// A download's servers now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Live {
    /// The servers its connections receive from (or ask) now, as `host` or `host:port`; the
    /// main address's first when it is one of them.
    pub servers: Vec<String>,
    /// Each connection's server: its id ([`crate::download::ConnView::id`]) and the server.
    pub connections: Vec<(u32, String)>,
    /// Which of those are other computers' DDMs on the home network, by their computer's name
    /// (as `servers` and `connections` name them).
    pub peers: Vec<String>,
}

/// Where a download's view comes from (its sources, `download::Sources`).
pub(crate) trait View: Send + Sync {
    fn live(&self) -> Live;
}

static VIEWS: Mutex<Option<HashMap<PathBuf, Weak<dyn View>>>> = Mutex::new(None);

/// The servers of the running download saving to `file`, when it uses more than one, or
/// another computer's DDM.
pub fn of(file: &Path) -> Option<Live> {
    let view = VIEWS.lock().unwrap().as_ref()?.get(file)?.upgrade()?;
    let live = view.live();
    let peer = live.servers.iter().any(|s| live.peers.contains(s));
    (live.servers.len() > 1 || peer).then_some(live)
}

/// `file`'s download shows `view` until the returned guard is dropped.
pub(crate) fn show(file: &Path, view: Weak<dyn View>) -> Shown {
    VIEWS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(file.to_owned(), view);
    Shown(file.to_owned())
}

pub(crate) struct Shown(PathBuf);

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some(m) = VIEWS.lock().unwrap().as_mut() {
            m.remove(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct Fixed(Live);

    impl View for Fixed {
        fn live(&self) -> Live {
            self.0.clone()
        }
    }

    #[test]
    fn shown_while_its_guard_lives_and_only_with_several_servers() {
        let file = Path::new("C:/Downloads/live-test.iso");
        let two: Arc<dyn View> = Arc::new(Fixed(Live {
            servers: vec!["main.example".into(), "m1.example".into()],
            connections: vec![(0, "main.example".into()), (1, "m1.example".into())],
            peers: Vec::new(),
        }));
        let guard = show(file, Arc::downgrade(&two));
        assert_eq!(of(file).unwrap().servers.len(), 2);
        drop(guard);
        assert!(of(file).is_none());
        let one: Arc<dyn View> = Arc::new(Fixed(Live {
            servers: vec!["main.example".into()],
            connections: Vec::new(),
            peers: Vec::new(),
        }));
        let _g = show(file, Arc::downgrade(&one));
        assert!(of(file).is_none(), "one server: nothing to show");
    }
}
