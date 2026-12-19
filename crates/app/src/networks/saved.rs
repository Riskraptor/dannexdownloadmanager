//! What the person set for their internet connections (in `Settings`, flattened: `nets_*`).

use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};

use super::Kind;

/// How often a data allowance starts again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Day,
    Week,
    #[default]
    Month,
}

impl Every {
    /// The first day of the period `today` is in; a month's starts on day `from` (1 to 28: a
    /// billing day), a week's on Monday.
    pub fn start(self, today: NaiveDate, from: u8) -> NaiveDate {
        match self {
            Every::Day => today,
            Every::Week => {
                let into = u64::from(today.weekday().num_days_from_monday());
                today.checked_sub_days(Days::new(into)).unwrap_or(today)
            }
            Every::Month => crate::network::cycle_start(today, from),
        }
    }

    /// The day the next period starts.
    pub fn next(self, today: NaiveDate, from: u8) -> NaiveDate {
        let after = |n| self.start(today, from).checked_add_days(Days::new(n));
        match self {
            Every::Day => after(1).unwrap_or(today),
            Every::Week => after(7).unwrap_or(today),
            Every::Month => crate::network::next_cycle(today, from),
        }
    }
}

/// One network's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub id: String,
    /// What it is and what the system called it when last seen, to show it while it is away.
    pub kind: Kind,
    pub system: String,
    /// The person's name for it; empty: the system's.
    pub called: String,
    /// Used for downloads; None: DDM decides (`plan`).
    pub on: Option<bool>,
    pub limit_on: bool,
    pub limit_kb: u64,
    pub data_on: bool,
    pub data_mb: u64,
    pub every: Every,
    /// The day of the month a monthly allowance starts again.
    pub day: u8,
    /// One of `COLOURS`; None: its kind's.
    pub colour: Option<u8>,
}

impl Default for Own {
    fn default() -> Own {
        Own {
            id: String::new(),
            kind: Kind::default(),
            system: String::new(),
            called: String::new(),
            on: None,
            limit_on: false,
            limit_kb: 1024,
            data_on: false,
            data_mb: 5 * 1024,
            every: Every::Month,
            day: 1,
            colour: None,
        }
    }
}

impl Own {
    /// Nothing the person chose: not worth keeping.
    pub fn plain(&self) -> bool {
        *self
            == Own {
                id: self.id.clone(),
                kind: self.kind,
                system: self.system.clone(),
                ..Own::default()
            }
    }

    /// Bytes a second.
    pub fn limit(&self) -> Option<u64> {
        self.limit_on.then(|| self.limit_kb.max(1) << 10)
    }

    /// Bytes a period.
    pub fn allowance(&self) -> Option<u64> {
        self.data_on.then(|| self.data_mb.max(1) << 20)
    }
}

/// The settings (in `Settings`, flattened).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Several {
    /// "Download over several internet connections at once". Off.
    #[serde(rename = "nets_on")]
    pub on: bool,
    /// The networks with settings of their own.
    #[serde(rename = "nets_own")]
    pub own: Vec<Own>,
}

impl Several {
    pub fn of(&self, id: &str) -> Option<&Own> {
        self.own.iter().find(|o| o.id == id)
    }

    /// Network `id`'s settings, to change.
    pub fn of_mut(&mut self, id: &str, kind: Kind, system: &str) -> &mut Own {
        let at = match self.own.iter().position(|o| o.id == id) {
            Some(i) => i,
            None => {
                self.own.push(Own {
                    id: id.to_owned(),
                    ..Own::default()
                });
                self.own.len() - 1
            }
        };
        let own = &mut self.own[at];
        own.kind = kind;
        if !system.is_empty() {
            system.clone_into(&mut own.system);
        }
        own
    }
}
