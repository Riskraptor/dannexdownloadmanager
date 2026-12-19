//! A download over several networks, as its progress window shows it: each one's share and
//! state, which connection is on which, who brought what, and what they add up to. Pure.

use mdm_engine::{NetworkState, NetworkView};

use super::{Net, Plan};

/// One network of the download.
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub id: String,
    pub name: String,
    /// Its colour (`networks::colour`).
    pub colour: u8,
    /// Used for this download.
    pub on: bool,
    /// How it does; None while the download doesn't run.
    pub view: Option<NetworkView>,
    /// Of what came in this run, 0 to 1.
    pub share: f64,
    /// Its speed in each of the last seconds, oldest first.
    pub seconds: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub list: Vec<Share>,
    /// Which network (its place in `list`) each connection is on.
    pub of: Vec<(u32, usize)>,
    /// What each brought in this run: `[from, to)` of the file.
    pub brought: Vec<(u64, u64, usize)>,
    /// Measured: together no faster than one of them alone.
    pub no_gain: bool,
}

impl Shown {
    /// The download running over `now`.
    pub fn running(now: &mdm_engine::Networks, plan: &Plan) -> Shown {
        let all: u64 = now.list.iter().map(|v| v.downloaded).sum();
        let list = now.list.iter().enumerate().map(|(i, v)| Share {
            id: v.id.clone(),
            name: v.name.clone(),
            colour: plan.get(&v.id).map_or(i as u8, |n| n.colour),
            on: v.state != NetworkState::Off,
            share: v.downloaded as f64 / all.max(1) as f64,
            view: Some(v.clone()),
            seconds: Vec::new(),
        });
        Shown {
            list: list.collect(),
            of: now.of.clone(),
            brought: now.brought.clone(),
            no_gain: now.no_gain,
        }
    }

    /// The download stopped, or not over several yet: `picked` are those it will use.
    pub fn idle(plan: &Plan, picked: &[String]) -> Shown {
        let one = |n: &Net| Share {
            id: n.id.clone(),
            name: n.name.clone(),
            colour: n.colour,
            on: picked.contains(&n.id),
            view: None,
            share: 0.0,
            seconds: Vec::new(),
        };
        Shown {
            list: plan.nets.iter().map(one).collect(),
            ..Shown::default()
        }
    }

    /// The network of connection `id`.
    pub fn network(&self, id: u32) -> Option<&Share> {
        let (_, at) = self.of.iter().find(|(c, _)| *c == id)?;
        self.list.get(*at)
    }

    /// How many bring something now, and how many times the speed of the fastest of them they
    /// reach together; None under 1.05, which nobody would feel.
    pub fn gain(&self) -> Option<(usize, f64)> {
        let speeds = self.list.iter().filter_map(|s| s.view.as_ref());
        let speeds: Vec<u64> = speeds.map(|v| v.speed).filter(|s| *s > 0).collect();
        let best = speeds.iter().copied().max()?;
        let times = speeds.iter().sum::<u64>() as f64 / best as f64;
        (speeds.len() > 1 && times >= 1.05).then_some((speeds.len(), times))
    }

    /// The segment map's columns (`width` of them for a file of `total` bytes) by who brought
    /// them: runs `(first, last, place in list)`. A column two networks share is the later one's.
    pub fn columns(&self, total: u64, width: usize) -> Vec<(usize, usize, usize)> {
        if total == 0 || width == 0 {
            return Vec::new();
        }
        let mut whose: Vec<Option<usize>> = vec![None; width];
        let at = |b: u64| (b as f64 / total as f64 * width as f64) as usize;
        for &(from, to, net) in &self.brought {
            let (a, b) = (at(from), at(to.min(total)).min(width));
            if a < b {
                whose[a..b].fill(Some(net));
            }
        }
        let mut out: Vec<(usize, usize, usize)> = Vec::new();
        for (i, net) in whose.iter().enumerate() {
            let Some(net) = *net else { continue };
            match out.last_mut() {
                Some((_, last, n)) if *n == net && *last + 1 == i => *last = i,
                _ => out.push((i, i, net)),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(id: &str, speed: u64, downloaded: u64) -> NetworkView {
        NetworkView {
            id: id.into(),
            name: id.to_uppercase(),
            state: NetworkState::Active,
            downloaded,
            speed,
            connections: 2,
            receiving: 2,
            cap: None,
            limit: None,
        }
    }

    fn shown(speeds: &[u64]) -> Shown {
        let list = speeds.iter().enumerate();
        let now = mdm_engine::Networks {
            list: list.map(|(i, s)| view(&format!("n{i}"), *s, *s)).collect(),
            ..mdm_engine::Networks::default()
        };
        Shown::running(&now, &Plan::default())
    }

    #[test]
    fn the_gain_is_over_the_fastest_alone() {
        assert_eq!(shown(&[1000, 800]).gain(), Some((2, 1.8)));
        assert_eq!(shown(&[1000, 20]).gain(), None, "nobody feels 2 %");
        assert_eq!(shown(&[1000, 0]).gain(), None);
        assert_eq!(shown(&[]).gain(), None);
        assert_eq!(shown(&[300, 100]).list[0].share, 0.75);
    }

    #[test]
    fn columns_by_who_brought_them() {
        let mut s = shown(&[1, 1]);
        s.brought = vec![(0, 500, 0), (500, 520, 1), (600, 1000, 1), (900, 2000, 0)];
        assert_eq!(
            s.columns(1000, 10),
            [(0, 4, 0), (6, 8, 1), (9, 9, 0)],
            "under a column wide: not drawn; past the end: cut"
        );
        assert!(s.columns(0, 10).is_empty());
    }
}
