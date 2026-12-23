//! Several internet connections at once, the main window's side (`crate::networks`): the plan
//! worked out from the adapters and the settings, put on the engine's board, which the downloads
//! running follow; each download's own choice of networks; and each network's data counted, which
//! its limit hangs on.

use std::sync::Arc;

use super::*;
use crate::networks::{self as nets, Plan};
use mdm_engine::networks::{Board, Choice};

/// How often the plan is worked out when nothing asks for it sooner.
const TICK: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Nets {
    board: Arc<Board>,
    plan: Arc<Plan>,
    found: Arc<nets::Found>,
    /// Each network's bytes already counted (its `Link::limiter`'s `taken`).
    counted: std::collections::HashMap<String, u64>,
    /// The networks each running download was given.
    choices: std::collections::HashMap<u64, Choice>,
    /// Each running download's networks, second by second: for its speed graph.
    speeds: std::collections::HashMap<(u64, String), Pace>,
    /// When the first of them was read, and the last.
    began: Option<Instant>,
    sampled: Option<Instant>,
    /// How many networks brought something then, all downloads together.
    bringing: usize,
    ticked: Option<Instant>,
    wakes: u64,
}

/// One network's speed in one download, and its bytes already counted there.
#[derive(Default)]
struct Pace {
    history: crate::speedgraph::History,
    counted: u64,
}

/// How often the networks' speeds are read.
const SAMPLE: Duration = Duration::from_millis(250);

impl Nets {
    /// The plan is worked out again at the next frame (the settings changed).
    pub(super) fn stale(&mut self) {
        self.ticked = None;
    }

    /// Download `item`'s networks for its progress window; None: it goes the usual way.
    pub(super) fn shown(&self, item: &Item) -> Option<nets::Shown> {
        if !item.is_engine_file() {
            return None;
        }
        if let Some(now) = item.live.as_ref().and_then(|l| l.dl.networks()) {
            let mut shown = nets::Shown::running(&now, &self.plan);
            for s in &mut shown.list {
                if let Some(pace) = self.speeds.get(&(item.id, s.id.clone())) {
                    s.seconds = pace.history.seconds().iter().copied().collect();
                }
            }
            return Some(shown);
        }
        // Stopped: those it will use, to change before it goes on.
        let waits = item.live.is_none() && item.status != Status::Complete;
        (waits && self.plan.active())
            .then(|| nets::Shown::idle(&self.plan, &picks(&self.plan, item.networks.as_deref())))
    }

    /// Each running download's speed over each network, read.
    fn sample(&mut self, items: &[Item]) {
        let now = Instant::now();
        if self.choices.is_empty() {
            self.bringing = 0;
            return;
        }
        if self.sampled.is_some_and(|t| now - t < SAMPLE) {
            return;
        }
        self.sampled = Some(now);
        let secs = (now - *self.began.get_or_insert(now)).as_secs_f64();
        self.speeds
            .retain(|(id, _), _| self.choices.contains_key(id));
        let mut bring = std::collections::HashSet::new();
        for item in items.iter().filter(|i| self.choices.contains_key(&i.id)) {
            let Some(over) = item.live.as_ref().and_then(|l| l.dl.networks()) else {
                continue;
            };
            for v in over.list {
                if v.speed > 0 {
                    bring.insert(v.id.clone());
                }
                let pace = self.speeds.entry((item.id, v.id)).or_default();
                let new = v.downloaded.saturating_sub(pace.counted);
                pace.counted = v.downloaded;
                pace.history.add(secs, new, true);
            }
        }
        self.bringing = bring.len();
    }

    /// How many networks bring something now, all downloads together.
    pub(super) fn bringing(&self) -> usize {
        self.bringing
    }
}

impl App {
    /// Once a second, and at once when an adapter changed: each network's data counted, the
    /// plan worked out, and the downloads running told.
    pub(super) fn networks_tick(&mut self, ctx: &egui::Context) {
        if !self.settings.several.on && self.nets.choices.is_empty() {
            // Off, for nearly everyone: no adapter is read, nothing is counted.
            self.nets.bringing = 0;
            if self.nets.ticked.is_none() || self.nets.plan.active() {
                self.nets.ticked = Some(Instant::now());
                self.nets.plan = Arc::new(Plan {
                    off: Some(nets::Off::Switch),
                    ..Plan::default()
                });
                let used = self.net.store().saved.nets.clone();
                nets::publish(self.nets.plan.clone(), Some(Arc::new(used)));
            }
            return;
        }
        self.nets.sample(&self.items);
        let found = nets::found(Some(ctx));
        let due = self.nets.ticked.is_none_or(|t| t.elapsed() >= TICK);
        if due || !Arc::ptr_eq(&found, &self.nets.found) {
            self.networks_look(found);
        }
        if !self.nets.choices.is_empty() {
            ctx.request_repaint_after(TICK);
        }
    }

    fn networks_look(&mut self, found: Arc<nets::Found>) {
        self.nets.ticked = Some(Instant::now());
        self.nets.found = found.clone();
        let today = crate::clock::now().date_naive();
        // First what came, so that a network's limit ends where its count says.
        let links = self.nets.board.links();
        let store = self.net.store();
        let mut came = false;
        for link in links {
            let taken = link.limiter().taken();
            let before = self.nets.counted.insert(link.id().to_owned(), taken);
            let new = taken.saturating_sub(before.unwrap_or(0));
            store.saved.add_net(today, link.id(), new);
            came |= new > 0;
        }
        if came {
            store.counted();
        }
        let used = &store.saved.nets;
        let plan = nets::plan(
            &self.settings.several,
            &found,
            &self.settings.net_adapter,
            today,
            |id, from| nets::used_since(used, id, from),
        );
        let used = (came || *nets::used() != *used).then(|| Arc::new(used.clone()));
        let counted = &self.nets.counted;
        let given = plan.given(|id| counted.get(id).copied().unwrap_or(0));
        self.nets.board.set(given);
        let wakes = nets::wakes();
        if wakes != self.nets.wakes {
            self.nets.wakes = wakes;
            self.nets.board.woke();
        }
        if *self.nets.plan != plan {
            self.nets.plan = Arc::new(plan);
        }
        nets::publish(self.nets.plan.clone(), used);
        self.networks_follow();
    }

    /// The downloads running take up what changed: a network ticked or not in Options, the
    /// feature switched off, a VPN that carries everything now.
    fn networks_follow(&mut self) {
        let live: Vec<(u64, Option<Vec<String>>)> = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .map(|i| (i.id, i.networks.clone()))
            .collect();
        self.nets
            .choices
            .retain(|id, _| live.iter().any(|l| l.0 == *id));
        for (id, own) in live {
            if let Some(choice) = self.nets.choices.get(&id) {
                let want = picks(&self.nets.plan, own.as_deref());
                let has = choice.picked().unwrap_or_default();
                for net in has.iter().filter(|n| !want.contains(n)) {
                    choice.switch(net, false);
                }
                for net in want.iter().filter(|n| !has.contains(n)) {
                    choice.switch(net, true);
                }
            }
        }
    }

    /// The networks download `id` goes over as it starts; None: the usual way, over the
    /// computer's main connection or the adapter chosen in Options.
    pub(super) fn networks_for(&mut self, id: u64) -> Option<Choice> {
        let own = self.item(id)?.networks.clone();
        let choice = self.networks_choice(own)?;
        self.nets.choices.insert(id, choice.clone());
        Some(choice)
    }

    /// The networks for a download with the choice `own` of its own.
    pub(super) fn networks_choice(&mut self, own: Option<Vec<String>>) -> Option<Choice> {
        if !self.settings.several.on || !self.route.is_any() {
            return None;
        }
        let found = nets::found(None);
        if self.nets.ticked.is_none() || !Arc::ptr_eq(&found, &self.nets.found) {
            self.networks_look(found);
        }
        if !self.nets.plan.active() {
            return None;
        }
        let want = picks(&self.nets.plan, own.as_deref());
        (!want.is_empty()).then(|| Choice::new(self.nets.board.clone(), Some(want)))
    }

    /// The networks chosen for download `id` in its Download File Info, kept with it; those of
    /// one started behind that window change at once.
    pub(super) fn set_networks(&mut self, id: u64, own: Option<&Vec<String>>) {
        if let Some(item) = self.item(id)
            && item.networks.as_ref() != own
        {
            item.networks = own.cloned();
            self.dirty = true;
            self.networks_follow();
        }
    }

    /// Download `id` uses network `net` or not, from now on (the progress window's switch). The
    /// last one stays: a download without any would only wait.
    pub(super) fn switch_network(&mut self, id: u64, net: &str, on: bool) {
        let plan = self.nets.plan.clone();
        let Some(item) = self.item(id) else { return };
        let mut want = picks(&plan, item.networks.as_deref());
        want.retain(|n| n != net);
        if on {
            want.push(net.to_owned());
        }
        if want.is_empty() {
            return;
        }
        item.networks = Some(want);
        self.dirty = true;
        self.networks_follow();
    }

    /// Download `id` may open `n` connections from now on, and whenever it goes on; what Options
    /// says is not kept as its own.
    pub(super) fn set_connections(&mut self, id: u64, n: u32) {
        let most = self.settings.connection_limit();
        let Some(url) = self.item(id).map(|i| i.url.clone()) else {
            return;
        };
        let usual = self.settings.connections_for(&url);
        let Some(item) = self.item(id) else { return };
        let n = n.clamp(1, most);
        item.connections = (n != usual).then_some(n);
        if let Some(l) = &item.live {
            l.dl.set_connections(n);
        }
        self.dirty = true;
    }

    /// The connection downloads use is metered: with several, all of those DDM itself picked.
    pub(super) fn metered_now(&self) -> bool {
        let several = self.nets.plan.metered();
        several.unwrap_or_else(|| self.net.cost().metered())
    }
}

/// How many connections download `item` may open, for its progress window; None: not a file
/// DDM's engine fetches, or one that is here.
pub(super) fn connections_shown(s: &Settings, item: &Item) -> Option<progress::Connections> {
    if !item.is_engine_file() || item.status == Status::Complete {
        return None;
    }
    let most = s.connection_limit();
    let usual = s.connections_for(&item.url);
    Some(progress::Connections {
        now: item.connections.map_or(usual, |n| n.clamp(1, most)),
        usual,
        most,
        one: item.resumable == Some(false),
    })
}

/// The networks a download goes over: its own choice, else those ticked in Options; only the
/// computer's main connection when something stands in the way.
fn picks(plan: &Plan, own: Option<&[String]>) -> Vec<String> {
    if !plan.active() {
        let main = plan.nets.iter().find(|n| n.main);
        let ready = || plan.nets.iter().find(|n| n.reach == nets::Reach::Ready);
        return main
            .or_else(ready)
            .map(|n| n.id.clone())
            .into_iter()
            .collect();
    }
    match own {
        Some(own) => {
            let known = |id: &&String| {
                let net = plan.get(id);
                net.is_none_or(|n| n.reach != nets::Reach::NotHeld)
            };
            own.iter().filter(known).cloned().collect()
        }
        None => plan.picked(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A download's own choice wins over Options'; a VPN that carries everything wins over both.
    #[test]
    fn a_downloads_networks() {
        let found = nets::Found {
            read: true,
            all: nets::test_list("Wi-Fi=127.0.0.2,wifi,main;Phone=127.0.0.3,phone"),
            ..nets::Found::default()
        };
        let several = nets::Several {
            on: true,
            ..nets::Several::default()
        };
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let plan = |f: &nets::Found| nets::plan(&several, f, "", day, |_, _| 0);
        let now = plan(&found);
        let own = ["test:phone".to_owned()];
        assert_eq!(picks(&now, None), ["test:wi-fi"]);
        assert_eq!(picks(&now, Some(&own)), ["test:phone"]);
        let mut vpn = found.clone();
        vpn.all[0].main = false;
        vpn.all.extend(nets::test_list("Tunnel=127.0.0.4,vpn,main"));
        assert_eq!(picks(&plan(&vpn), Some(&own)), ["test:tunnel"]);
    }
    /// The number shown is the download's own, else Options' for its site, within what Options
    /// lets any download have; a finished file and a torrent have none.
    #[test]
    fn a_download_shows_the_connections_it_may_open() {
        let mut s = Settings::default();
        let url = url::Url::parse("https://files.test/a.zip").unwrap();
        let mut item = Item::new(1, url, "a.zip".into(), Category::Compressed);
        let shown = |s: &Settings, i: &Item| connections_shown(s, i).map(|c| (c.now, c.usual));
        assert_eq!(shown(&s, &item), Some((8, 8)));
        item.connections = Some(100);
        assert_eq!(shown(&s, &item), Some((32, 8)));
        s.many_connections = true;
        s.site_mut("files.test").connections = 3;
        assert_eq!(shown(&s, &item), Some((100, 3)));
        // It is kept with the download, and a list from before has none.
        let saved = serde_json::to_value(item.saved_copy()).unwrap();
        assert_eq!(saved["connections"], 100);
        item.connections = None;
        let saved = serde_json::to_value(item.saved_copy()).unwrap();
        assert!(saved.get("connections").is_none());
        item.resumable = Some(false);
        assert!(connections_shown(&s, &item).unwrap().one);
        item.status = Status::Complete;
        assert_eq!(shown(&s, &item), None);
    }
}
