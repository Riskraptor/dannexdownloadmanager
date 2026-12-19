//! The internet connections the download will go over (beyond IDM, crate::networks): a tick
//! each, there once several are switched on in Options and two of them can be used. Ticked as
//! Options says; a choice made here stays with the download.

use super::*;
use crate::networks::{Net, Plan, Reach};

/// The row's height.
pub(super) const NETWORKS_ROW: f32 = 26.0;

/// The networks of the row: those that can be used now, when there is a choice.
fn offered(plan: &Plan) -> Vec<&Net> {
    let ready = |n: &&Net| n.reach == Reach::Ready && !n.spent();
    let list: Vec<&Net> = plan.nets.iter().filter(ready).collect();
    match plan.active() && list.len() > 1 {
        true => list,
        false => Vec::new(),
    }
}

/// Whether the window has the row.
pub(super) fn shown() -> bool {
    !offered(&crate::networks::now()).is_empty()
}

/// The choice after network `id` was ticked or not; `own`: the one so far. The last one stays.
fn switched(plan: &Plan, own: Option<&[String]>, id: &str, on: bool) -> Option<Vec<String>> {
    let mut want = own.map_or_else(|| plan.picked(), <[String]>::to_vec);
    want.retain(|n| n != id);
    if on {
        want.push(id.to_owned());
    }
    let works = |n: &&Net| want.contains(&n.id);
    let any = offered(plan).iter().any(works);
    any.then_some(want)
}

impl FileInfo {
    /// The row at `y`: its label ends at `lx`, its ticks start at `fx`.
    pub(super) fn networks_row(&mut self, ui: &mut Ui, o: Pos2, lx: f32, fx: f32, y: f32) {
        let p = ui.painter().clone();
        let plan = crate::networks::now();
        winui::text_right(
            &p,
            o.x + lx,
            o.y + y + 11.0,
            crate::i18n::t("Networks"),
            winui::TEXT(),
        );
        let list = offered(&plan);
        let end = 462.0;
        let each = (end - fx) / list.len().min(4) as f32;
        for (i, net) in list.iter().take(4).enumerate() {
            let x = fx + each * i as f32;
            let picked = self.networks.as_ref();
            let mut on = picked.map_or(net.on, |p| p.contains(&net.id));
            let was = on;
            let dot = r(o, x + 18.0, y + 2.0, 9.0, 9.0);
            let colour = crate::networks::colour(net.colour, crate::theme::dark());
            p.rect_filled(dot, 2.0, colour);
            // The caption after its colour: the box draws none of its own.
            let tick = winui::checkbox_until(ui, o + vec2(x, y), &mut on, "", true, None);
            winui::expose(&tick, egui::Role::CheckBox, &net.name, true, Some(on));
            let right = o.x + x + each - 8.0;
            let ink = winui::TEXT();
            let at = (o.x + x + 31.0, o.y + y + 11.0);
            let (rc, cut) = winui::text_fit(&p, at.0, at.1, &net.name, ink, right);
            // In English: `caption_click` places it on screen.
            let caption =
                egui::Rect::from_min_size(o + vec2(x + 16.0, y - 2.0), vec2(each - 24.0, 17.0));
            let salt = (self.slot, "net", i);
            let said = winui::caption_click(ui, caption, salt, &mut on, true);
            if cut {
                winui::full_on_hover(ui, rc, salt, &net.name);
            }
            // i18n: Download File Info: tooltip of an internet connection's tick
            let tip = crate::i18n::t("Download over this internet connection too");
            tick.union(said).on_hover_text(tip);
            if on != was
                && let Some(want) = switched(&plan, self.networks.as_deref(), &net.id, on)
            {
                self.networks = Some(want);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::networks::{self as nets, Found, Several};

    #[test]
    fn a_choice_for_one_download() {
        let found = Found {
            read: true,
            all: nets::test_list(
                "Wi-Fi=127.0.0.2,wifi,main;Cable=127.0.0.3,cable;Phone=127.0.0.4,phone",
            ),
            ..Found::default()
        };
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let mut several = Several::default();
        assert!(offered(&nets::plan(&several, &found, "", day, |_, _| 0)).is_empty());
        several.on = true;
        let plan = nets::plan(&several, &found, "", day, |_, _| 0);
        assert_eq!(offered(&plan).len(), 3);
        // From Options' ticks (the phone's data costs: not ticked by itself), one more.
        let with_phone = switched(&plan, None, "test:phone", true).unwrap();
        assert_eq!(with_phone, ["test:wi-fi", "test:cable", "test:phone"]);
        // Down to one; the last one can't be taken out.
        let two = switched(&plan, Some(&with_phone), "test:cable", false).unwrap();
        let one = switched(&plan, Some(&two), "test:wi-fi", false).unwrap();
        assert_eq!(one, ["test:phone"]);
        assert_eq!(switched(&plan, Some(&one), "test:phone", false), None);
    }
}
