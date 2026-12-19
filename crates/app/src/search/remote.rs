//! Torrent search for paired devices and the automation API (`mdm_ipc::api::Search*`): the
//! same results as the Search view, by page; a torrent's files; asking the DHT now. Answered off
//! the window's thread, by the service (the index) or at once (a lookup started).

use std::sync::{Arc, Mutex};

use mdm_ipc::api::{
    self, ErrorAnswer, SearchAnswer, SearchDetails, SearchFile, SearchNowAnswer, SearchQuery,
    SearchResult, line,
};
use mdm_search::index::query;
use mdm_search::{Filters, Hit, Id, Index, Kind, Order};

use super::menu::magnet;
use super::service::{Lookup, RemoteAsk, Service, Shared, State};

pub fn error(code: &str, why: &str) -> String {
    line(&ErrorAnswer {
        error: why.into(),
        code: Some(code.into()),
    })
}

pub fn kind_key(k: Kind) -> &'static str {
    match k {
        Kind::Video => "video",
        Kind::Audio => "audio",
        Kind::Software => "software",
        Kind::Document => "document",
        Kind::Image => "image",
        Kind::Archive => "archive",
        Kind::Other => "other",
    }
}

fn kind_of(key: &str) -> Option<Kind> {
    Kind::ALL.into_iter().find(|k| kind_key(*k) == key)
}

/// A sort's name as the index's order and direction (a leading `-` turns it).
fn order_of(sort: Option<&str>) -> (Order, bool) {
    let s = sort.unwrap_or("relevance");
    let (name, turned) = match s.strip_prefix('-') {
        Some(n) => (n, true),
        None => (s, false),
    };
    let order = match name {
        "name" => Order::Name,
        "size" => Order::Size,
        "seeds" => Order::Seeds,
        "added" => Order::Added,
        _ => Order::Relevance,
    };
    (order, turned)
}

pub fn result_of(h: &Hit) -> SearchResult {
    SearchResult {
        hash: h.hash.hex(),
        name: h.name.clone(),
        size: h.size,
        files: h.files,
        kind: kind_key(h.kind).to_owned(),
        seeds: h.seeds,
        peers: h.leechers,
        added: h.added,
        checked: h.checked,
        magnet: magnet(&h.hash, &h.name),
    }
}

/// The service's answer to `ask`, from the index.
pub fn answer(ix: &Index, shared: &Arc<Mutex<Shared>>, ask: RemoteAsk) -> String {
    let (indexed, state, per_hour, lookups) = {
        let s = shared.lock().unwrap();
        (s.totals.torrents, s.state, s.per_hour, s.lookups.clone())
    };
    match ask {
        RemoteAsk::Search(q, adult) => {
            let mut a = search(ix, &q, adult, indexed, state == State::Crawling);
            a.state = state_key(state).to_owned();
            a.per_hour = per_hour.round().clamp(0.0, u32::MAX as f64) as u32;
            line(&a)
        }
        RemoteAsk::Details(hash) => match ix.details(&hash) {
            Some(d) => line(&SearchDetails {
                torrent: result_of(&d.hit),
                files: d
                    .files
                    .iter()
                    .map(|f| SearchFile {
                        path: f.path.clone(),
                        size: f.size,
                    })
                    .collect(),
                trackers: Vec::new(),
                verified: d.hit.verified,
            }),
            None if lookups
                .iter()
                .any(|(h, l)| *h == hash && *l == Lookup::Running) =>
            {
                error(
                    api::search::LOOKING,
                    "DDM is asking the DHT for this torrent",
                )
            }
            None => error(api::search::NOT_FOUND, "this torrent isn't in the index"),
        },
    }
}

/// The crawl's state as the API names it ([`api::search::STATES`]).
pub fn state_key(s: State) -> &'static str {
    use super::service::Pause;
    match s {
        State::Crawling => "crawling",
        State::Starting => "starting",
        State::Waiting(Pause::Metered) => "waiting-metered",
        State::Waiting(Pause::DataPlan) => "waiting-plan",
        State::Waiting(Pause::Downloads) => "waiting-downloads",
        State::Waiting(Pause::Network) | State::NoNetwork => "no-network",
        State::Off => "off",
    }
}

fn search(ix: &Index, q: &SearchQuery, adult: bool, indexed: u64, crawling: bool) -> SearchAnswer {
    let page = q.page.max(1);
    let per = api::search::PAGE;
    let mut answer = SearchAnswer {
        page,
        indexed,
        crawling,
        ..SearchAnswer::default()
    };
    // A magnet link or a hash: that torrent alone, when the index has it.
    if let Some(hash) = query::hash_of(&q.q) {
        if let Some(d) = ix.details(&hash) {
            answer.results = vec![result_of(&d.hit)];
            answer.total = 1;
            answer.pages = 1;
        }
        return answer;
    }
    let filters = Filters {
        kinds: q.kind.as_deref().and_then(kind_of).into_iter().collect(),
        min_size: q.min.unwrap_or(0),
        max_size: q.max.unwrap_or(u64::MAX),
        since: 0,
        adult,
    };
    let (order, turned) = order_of(q.sort.as_deref());
    // The next pages from the first's results, kept (no search again, the same answer paged).
    let r = ix
        .search_page(page == 1, &q.q, &filters, order, turned)
        .unwrap_or_default();
    answer.total = r.total as u64;
    answer.pages = (r.hits.len() as u32).div_ceil(per);
    answer.results = r
        .hits
        .iter()
        .skip(((page - 1) * per) as usize)
        .take(per as usize)
        .map(result_of)
        .collect();
    answer
}

/// `search_now`, answered at once: a hash's lookup started, or Look for more.
pub fn now(svc: &Service, q: &str) -> String {
    match query::hash_of(q) {
        Some(hash) => {
            svc.fetch(hash);
            line(&SearchNowAnswer {
                started: api::search::LOOKUP.into(),
                hash: Some(hash.hex()),
                minutes: None,
            })
        }
        None => {
            svc.look_more();
            line(&SearchNowAnswer {
                started: api::search::LOOK_MORE.into(),
                hash: None,
                minutes: Some((super::service::BURST.as_secs() / 60) as u32),
            })
        }
    }
}

/// A hash as the API gives it (40 hex digits).
pub fn hash(s: &str) -> Option<Id> {
    Id::from_hex(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_and_kinds_read_as_the_api_names_them() {
        assert_eq!(order_of(None), (Order::Relevance, false));
        assert_eq!(order_of(Some("-size")), (Order::Size, true));
        assert_eq!(order_of(Some("added")), (Order::Added, false));
        for (k, key) in Kind::ALL.iter().zip(api::search::KINDS) {
            assert_eq!(kind_key(*k), key);
            assert_eq!(kind_of(key), Some(*k));
        }
        for s in api::search::SORTS {
            assert!(s == "relevance" || order_of(Some(s)).0 != Order::Relevance);
        }
        use super::super::service::Pause;
        for s in [
            State::Crawling,
            State::Starting,
            State::Waiting(Pause::Metered),
            State::Waiting(Pause::DataPlan),
            State::Waiting(Pause::Downloads),
            State::Waiting(Pause::Network),
            State::NoNetwork,
            State::Off,
        ] {
            assert!(api::search::STATES.contains(&state_key(s)));
        }
    }
}
