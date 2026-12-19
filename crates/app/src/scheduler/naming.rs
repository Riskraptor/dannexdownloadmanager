//! New queue: the window asking for its name.

use super::*;

/// The name proposed for a new queue: the first number from `n` on that no queue has.
fn free_name(n: usize, used: &[String]) -> String {
    let free = |name: &String| {
        !used
            .iter()
            .any(|u| u.trim().to_lowercase() == name.to_lowercase())
    };
    (n..=n + used.len())
        .map(queue_name)
        .find(free)
        .unwrap_or_else(|| queue_name(n))
}

impl Scheduler {
    /// The names in use, as stored and as shown (a built-in queue's in the interface's language).
    fn names(&self) -> Vec<String> {
        self.queues
            .iter()
            .flat_map(|q| [q.name.clone(), crate::i18n::t(&q.name).to_owned()])
            .collect()
    }

    /// Ask for a new queue's name.
    pub(super) fn ask_name(&mut self) {
        self.naming = Some(free_name(self.queues.len() + 1, &self.names()));
    }

    /// New queue → its name (client 279 × 120).
    pub(super) fn name_prompt(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.naming.take() else {
            return;
        };
        let names = self.names();
        // Above the Scheduler: opened with it (Create new queue in a menu), it could come up behind,
        // and the Scheduler, waiting for it, took no click.
        let outcome = crate::dialogs::question(
            ctx,
            "queue-name",
            // i18n: Scheduler → New queue: the window asking for the new queue's name
            "New queue",
            [279.0, 120.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                text(
                    &p,
                    o.x + 11.0,
                    o.y + 33.0,
                    // i18n: Scheduler → New queue: the line over the name box
                    crate::i18n::t("Name of the new queue:"),
                    LIGHT_TEXT(),
                );
                let edit =
                    winui::edit_light(ui, r(o, 11.0, 46.0, 258.0, 23.0), &mut name, true, false);
                if !ui.data(|d| {
                    d.get_temp::<bool>(egui::Id::unique("queue-name-focused"))
                        .unwrap_or(false)
                }) {
                    edit.request_focus();
                    ui.data_mut(|d| d.insert_temp(egui::Id::unique("queue-name-focused"), true));
                }
                // An empty name or one in use holds OK back, saying which.
                let typed = name.trim();
                let why = if typed.is_empty() {
                    // i18n: why OK is greyed when naming a new queue
                    Some("Type the queue's name")
                } else if names
                    .iter()
                    .any(|n| n.to_lowercase() == typed.to_lowercase())
                {
                    // i18n: why OK is greyed when naming a new queue
                    Some("There is already a queue with this name")
                } else {
                    None
                };
                let ok = winui::button_light(
                    ui,
                    r(o, 55.0, 87.0, 73.0, 21.0),
                    "OK",
                    if why.is_some() {
                        ButtonKind::Disabled
                    } else {
                        ButtonKind::Default
                    },
                    false,
                );
                let ok = winui::why_disabled(ok, why.is_some(), why.unwrap_or("")).clicked()
                    && why.is_none();
                if let Some(w) = why.filter(|_| !typed.is_empty()) {
                    winui::fit(
                        ui,
                        &p,
                        o.x + 11.0,
                        o.y + 80.0,
                        crate::i18n::t(w),
                        winui::ERROR(),
                        o.x + 269.0,
                        "queue-name-taken",
                    );
                }
                let cancel = winui::button_light(
                    ui,
                    r(o, 148.0, 87.0, 73.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || (why.is_none() && winui::enter_pressed(ui)) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        );
        match outcome {
            Outcome::Open => self.naming = Some(name),
            Outcome::Done(()) => {
                let name = name.trim();
                let taken = self
                    .queues
                    .iter()
                    .any(|q| q.name.to_lowercase() == name.to_lowercase());
                if name.is_empty() || taken {
                    self.naming = Some(name.to_owned()); // keep asking
                } else {
                    let q = Queue::new(name, false);
                    self.forms.push(Form::of(&q));
                    self.queues.push(q);
                    self.selected = self.queues.len() - 1;
                    self.tab = Tab::Schedule;
                    ctx.data_mut(|d| d.remove::<bool>(egui::Id::unique("queue-name-focused")));
                }
            }
            Outcome::Closed => {
                ctx.data_mut(|d| d.remove::<bool>(egui::Id::unique("queue-name-focused")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_queue_is_offered_a_name_no_queue_has() {
        let used = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let main = "Main download queue";
        assert_eq!(free_name(2, &used(&[main])), queue_name(2));
        // "Queue # 2" deleted, "Queue # 3" still there: two queues, and the third name is taken.
        let three = queue_name(3);
        assert_eq!(free_name(3, &used(&[main, &three])), queue_name(4));
        assert_eq!(
            free_name(3, &used(&[main, &three.to_uppercase(), &queue_name(4)])),
            queue_name(5)
        );
    }
}
