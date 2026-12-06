//! A paired phone's searches and a torrent's details, answered beside the window: the remote
//! control hands them to the search's service itself (`mdm_ipc::Sink::with_door`), so none
//! waits for the window's next pass. A hidden window's passes come 100 ms apart, and only
//! Windows can ask for one at once (`starttime::nudge`): on Linux and macOS each question
//! waited up to that long. Everything else (search turned off, the remote control off, asking
//! for search to be turned on, Look for more) goes through the window as before.

use std::sync::{Arc, Mutex};

use super::service::{Asker, RemoteAsk};

/// What the window last said the lane may answer (`Lane::open`).
#[derive(Clone)]
struct Open {
    asker: Asker,
    /// Adult results shown (the computer's setting).
    adult: bool,
    /// The remote control turned on (the phone's questions), the automation API (the rest).
    remote_on: bool,
    api_on: bool,
}

#[derive(Clone, Default)]
pub struct Lane(Arc<Mutex<Option<Open>>>);

impl Lane {
    /// Open while torrent search is on with its service started (`asker`); closed (None), the
    /// window answers.
    pub fn open(&self, asker: Option<Asker>, adult: bool, remote_on: bool, api_on: bool) {
        *self.0.lock().unwrap() = asker.map(|asker| Open {
            asker,
            adult,
            remote_on,
            api_on,
        });
    }

    /// The remote control's door (`mdm_ipc::Sink::with_door`).
    pub fn door(&self) -> mdm_ipc::Door {
        let lane = self.clone();
        Arc::new(move |cmd, reply| lane.take(cmd, reply))
    }

    fn take(&self, cmd: &mdm_ipc::Command, reply: &std::sync::mpsc::SyncSender<String>) -> bool {
        let Some(open) = self.0.lock().unwrap().clone() else {
            return false;
        };
        // A refusal is the window's to give, with its words; so is asking it to turn search on.
        if (cmd.remote && !open.remote_on)
            || (!cmd.remote && !open.api_on)
            || cmd.search_ask_on.is_some()
        {
            return false;
        }
        let ask = if let Some(q) = &cmd.search {
            RemoteAsk::Search(q.clone(), open.adult)
        } else if let Some(hash) = cmd.search_details.as_deref().and_then(super::remote::hash) {
            RemoteAsk::Details(hash)
        } else {
            return false;
        };
        open.asker.remote(ask, reply.clone())
    }
}
