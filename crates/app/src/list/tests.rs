use super::*;

#[test]
fn data_cells_keep_their_own_direction() {
    const FSI: char = '\u{2068}';
    const LRI: char = '\u{2066}';
    const PDI: char = '\u{2069}';
    // A file name and a description: first-strong isolates, whatever their script.
    assert_eq!(cell_text(0, "تقرير.pdf"), format!("{FSI}تقرير.pdf{PDI}"));
    assert_eq!(cell_text(0, "report.zip"), format!("{FSI}report.zip{PDI}"));
    assert_eq!(cell_text(7, "ملاحظة"), format!("{FSI}ملاحظة{PDI}"));
    // Dates read left to right.
    assert_eq!(
        cell_text(ADDED, "Oct 29 2026 20:00:00"),
        format!("{LRI}Oct 29 2026 20:00:00{PDI}")
    );
    assert_eq!(cell_text(6, "Oct 29"), format!("{LRI}Oct 29{PDI}"));
    // Interface text (a status) is laid out in the interface's direction as it is.
    assert_eq!(cell_text(3, "Complete"), "Complete");
    // So is every speed, its unit being a word (an average and an upload stood the other way
    // round than the transfer rate beside them).
    for speed in [5, UPLOAD, AVERAGE] {
        assert_eq!(cell_text(speed, "2.0 MB/sec"), "2.0 MB/sec");
    }
    // A cut keeps the "..." inside the isolate: the closing mark goes, the dots follow the
    // name, not the paragraph.
    let cut: String = cell_text(0, "abcdef").chars().take(4).collect::<String>() + "...";
    assert_eq!(cut, format!("{FSI}abc..."));
}

fn spans(st: &ListState) -> Vec<(usize, f32, f32)> {
    let mut x = 0.0;
    st.shown()
        .into_iter()
        .map(|c| {
            let s = (c, x, x + st.widths[c] - 1.0);
            x += st.widths[c];
            s
        })
        .collect()
}

#[test]
fn moving_a_column_right_and_left() {
    let mut st = ListState::default();
    let cols = spans(&st);
    // Drop "File Name" (slot 0) at the boundary after "Size" (x = 150 + 20 + 75 = 245); Source,
    // hidden by default, stays first.
    move_column(&mut st, &cols, 0, 246.0);
    assert_eq!(st.order[0], SOURCE);
    assert_eq!(st.shown()[..4], [1, 2, 0, 3]);
    let cols = spans(&st);
    // And to the very left of the shown ones.
    move_column(&mut st, &cols, 0, 1.0);
    assert_eq!(st.order[0], SOURCE);
    assert_eq!(st.shown()[..3], [0, 1, 2]);
    assert_eq!(st.shown()[0], 0);
}

fn row(source: &str, status: &'static str, name: &str, queued: bool) -> Row {
    let mut cells: [String; COLS] = Default::default();
    cells[0] = name.into();
    cells[SOURCE] = source.into();
    Row {
        status_group: status,
        icon: IconKey::Silk("page_white"),
        queued,
        dimmed: false,
        cells,
    }
}

/// A list of 10,000 rows makes only the rows it draws each frame (it made every row's
/// texts, 40 ms a frame), and its wheel glides it a part of a row at a time, drawn there.
#[test]
fn a_long_list_makes_only_the_rows_in_view() {
    struct Counted {
        n: usize,
        made: std::cell::Cell<usize>,
    }
    impl Rows for Counted {
        fn len(&self) -> usize {
            self.n
        }
        fn row(&self, i: usize) -> Row {
            self.made.set(self.made.get() + 1);
            row("Web", "Complete", &format!("file-{i:05}.zip"), false)
        }
    }
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    winui::install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    let rows = Counted {
        n: 10_000,
        made: std::cell::Cell::new(0),
    };
    let selected = vec![false; rows.n];
    let mut st = ListState::default();
    let mut t = 0.0;
    let mut frame = |st: &mut ListState, events: Vec<egui::Event>| {
        t += 1.0 / 60.0;
        rows.made.set(0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(900.0, 600.0),
            )),
            time: Some(t),
            predicted_dt: 1.0 / 60.0,
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let outer = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(800.0, 400.0));
            show(
                ui,
                outer,
                st,
                &rows,
                &selected,
                None,
                &mut ShellIcons,
                &|_| String::new(),
            );
        });
        out.textures_delta.clear();
        rows.made.get()
    };
    let made = frame(&mut st, vec![egui::Event::PointerMoved(pos2(300.0, 200.0))]);
    // The rows' room: the box less its frame and the header.
    let page = ((400.0 - 4.0 - header_h()) / st.row_h()).ceil() as usize;
    assert!(
        (page..=page + 3).contains(&made),
        "{made} rows made for a view of about {page}"
    );
    // A notch of the wheel: the list is part of the way there after a frame (between rows),
    // all of it after a few, on a whole row.
    let notch = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    };
    frame(&mut st, vec![notch]);
    let row_h = st.row_h();
    assert!(st.scroll > 0.0 && st.scroll % row_h != 0.0, "{}", st.scroll);
    for _ in 0..40 {
        assert!(frame(&mut st, vec![]) <= page + 3);
    }
    assert!(st.scroll > 0.0 && st.scroll % row_h == 0.0, "{}", st.scroll);
}

#[test]
fn filters_by_values_and_text() {
    let mut st = ListState::default();
    // Source shown (off by default): a hidden column's filter filters nothing.
    st.set_visible(SOURCE, true);
    let rows = [
        row("Web", "Complete", "Setup.EXE", false),
        row("Torrent", "Downloading", "debian.iso", true),
        row("Web", "Error", "notes.pdf", false),
    ];
    let shown = |st: &ListState| rows.iter().filter(|r| matches(st, r)).count();
    assert_eq!(shown(&st), 3);
    st.filters[SOURCE] = Some(Filter::Values(vec!["Torrent"]));
    assert_eq!(shown(&st), 1);
    st.filters[SOURCE] = None;
    st.filters[3] = Some(Filter::Values(vec!["Complete", "Error"]));
    assert_eq!(shown(&st), 2);
    st.filters[0] = Some(Filter::Text("setup".into()));
    assert_eq!(shown(&st), 1, "case-insensitive, combined with the others");
    st.filters = vec![None; COLS];
    st.filters[1] = Some(Filter::Values(vec!["In a queue"]));
    assert_eq!(shown(&st), 1);
}

/// The slots are fixed, so a title inserted in the middle of [`TITLES`] would name the wrong
/// column — the screenshots caught exactly that.
#[test]
fn each_titles_slot_names_its_own_column() {
    assert_eq!(TITLES[0], "File Name");
    assert_eq!(TITLES[6], "Last Try Date");
    assert_eq!(TITLES[7], "Description");
    assert_eq!(TITLES[ADDED], "Added");
    assert_eq!(TITLES[SOURCE], "Source");
    assert_eq!(TITLES[UPLOAD], "Upload speed");
    assert_eq!(TITLES[PEERS], "Peers");
    assert_eq!(TITLES[RATIO], "Share ratio");
    assert_eq!(whole_name(1), "Queue");
    assert_eq!(whole_name(STATE), "Status icon");
    assert_eq!(whole_name(RATIO), "Share ratio");
}

/// View → Font: each size larger than the one before, its rows never lower than the theme's
/// (the 16-point icons fill them), and Normal exactly the theme's look.
#[test]
fn font_sizes_grow_in_order_and_rows_with_them() {
    let theme = crate::theme::metrics().list_row;
    let mut st = ListState::default();
    assert_eq!(st.font, FontSize::Normal);
    assert_eq!(st.row_h(), theme);
    assert_eq!(FontSize::Normal.grow(), 0.0);
    assert_eq!(FontSize::Normal.baseline_shift(), 0.0);
    assert_eq!(FontSize::Normal.icon_shift(), 0.0);
    let mut last: Option<(f32, f32)> = None;
    for size in FontSize::ALL {
        st.font = size;
        assert!(st.row_h() >= theme, "{size:?}");
        // The text stays inside its row, above the grid line.
        assert!(12.0 + size.baseline_shift() < st.row_h() - 1.0, "{size:?}");
        assert!(size.icon_shift() + 16.0 <= st.row_h() - 1.0, "{size:?}");
        if let Some((grow, row)) = last {
            assert!(size.grow() > grow && st.row_h() >= row, "{size:?}");
        }
        last = Some((size.grow(), st.row_h()));
        assert_eq!(FontSize::from_key(size.key()), Some(size));
    }
    assert_eq!(FontSize::from_key("huge"), None);
    // Comfortable rows are taller, their text and icons still in their middle.
    st.font = FontSize::Normal;
    st.density = crate::look::Density::Comfortable;
    assert_eq!(st.row_h(), theme + 6.0);
    assert_eq!(st.density_shift(), 3.0);
    assert!(12.0 + st.density_shift() < st.row_h() - 1.0);
}

#[test]
fn hidden_columns_keep_their_place() {
    let mut st = ListState::default();
    st.visible[1] = false; // hide "Q"
    let cols = spans(&st);
    move_column(&mut st, &cols, 7, 0.0); // Description to the front
    assert_eq!(st.shown()[0], 7);
    assert!(st.order.contains(&1));
    assert_eq!(st.order.len(), COLS);
    // Q kept its place after File Name: shown again, it is back there.
    let q = st.order.iter().position(|c| *c == 1).unwrap();
    assert_eq!(st.order[q - 1], 0);
    assert_eq!(st.order[q + 1], 2);
}

/// The owner's report: "when I remove the columns IDM behaves better". Hidden columns close
/// up with their widths kept (nothing else resizes), and take their sort and filter with
/// them; File Name always shows; the layout keeps them hidden after a restart.
#[test]
fn hiding_columns_closes_them_up_and_drops_their_sort_and_filter() {
    let mut st = ListState {
        sort: Some((5, true)),
        ..ListState::default()
    };
    st.filters[4] = Some(Filter::Text("min".into()));
    st.filter_open = Some((4, pos2(0.0, 0.0)));
    let widths = st.widths;
    for c in [4, 5, 7] {
        st.set_visible(c, false);
    }
    assert_eq!(st.widths, widths, "no width changes");
    assert_eq!(st.sort, None, "not sorted by a hidden column");
    assert_eq!(st.filters[4], None);
    assert_eq!(st.filter_open, None);
    // The others close up, left to right, in their order, each its own width.
    let cols = spans(&st);
    let shown: Vec<usize> = cols.iter().map(|c| c.0).collect();
    assert_eq!(shown, [0, 1, 2, 3, 6]);
    for w in cols.windows(2) {
        assert_eq!(
            w[0].2 + 1.0,
            w[1].1,
            "no gap between {:?} and {:?}",
            w[0],
            w[1]
        );
    }
    for (c, x0, x1) in &cols {
        assert_eq!(x1 - x0 + 1.0, widths[*c]);
    }
    // File Name can't be hidden.
    st.set_visible(0, false);
    assert!(st.visible[0]);
    // Kept with the list: hidden after a restart, sort and all.
    let mut back = ListState::default();
    back.apply(st.layout());
    assert_eq!(back.visible, st.visible);
    assert_eq!(back.widths, st.widths);
    assert_eq!(back.order, st.order);
    // A sort saved on a column that is hidden isn't taken back.
    let mut l = st.layout();
    l.sort = Some((4, false));
    back.apply(l);
    assert_eq!(back.sort, None);
}

#[test]
fn a_layout_saved_before_the_added_columns_still_loads() {
    let old = Layout {
        order: vec![0, 2, 1, 3, 4, 5, 6, 7],
        widths: vec![200.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 300.0],
        visible: vec![true; 8],
        sort: Some((2, false)),
        auto: Vec::new(),
    };
    let mut st = ListState::default();
    st.apply(old);
    // Source first, the three torrent columns after Transfer rate, Added after Last Try Date.
    assert_eq!(
        st.order,
        [
            SOURCE, STATE, 0, 2, LENGTH, 1, 3, 4, 5, UPLOAD, PEERS, RATIO, AVERAGE, 6, ADDED,
            SAVED_TO, 7
        ]
    );
    assert_eq!(st.widths[0], 200.0, "the saved widths stay");
    assert_eq!(st.widths[ADDED], DEFAULT_WIDTHS[ADDED]);
    // A layout saved before they existed (and changed: Q moved) gets their defaults: Added
    // and Source offered but off, the torrent columns following the view.
    assert!(!st.is_shown(ADDED) && !st.is_shown(SOURCE));
    assert_eq!(st.widths[UPLOAD], DEFAULT_WIDTHS[UPLOAD]);
    assert_eq!(st.widths[PEERS], DEFAULT_WIDTHS[PEERS]);
    assert_eq!(st.widths[RATIO], DEFAULT_WIDTHS[RATIO]);
    assert!(st.auto[UPLOAD] && st.auto[PEERS] && st.auto[RATIO]);
    assert!(
        (0..8).all(|c| st.is_shown(c)),
        "its own columns as it had them"
    );
    assert_eq!(st.sort, Some((2, false)));
}

/// View → Arrange files → By Save Path / Referer / Parent Web Page: kept with the layout and
/// read back; a slot the list doesn't know reads as unsorted.
#[test]
fn the_arrange_orders_without_a_column_are_kept() {
    let mut st = ListState::default();
    for (saved, read) in [
        (Some((BY_PAGE, true)), Some((BY_PAGE, true))),
        (Some((BY_SAVE_PATH, false)), Some((BY_SAVE_PATH, false))),
        (Some((99, true)), None),
    ] {
        let mut l = st.layout();
        l.sort = saved;
        st.apply(l);
        assert_eq!(st.sort, read);
    }
}

/// #357: a layout saved between "Source" and the torrent columns gets them in the same
/// place, and a layout that names a column twice is still ignored.
#[test]
fn a_layout_saved_before_the_torrent_columns_gets_them() {
    let old = Layout {
        order: vec![SOURCE, 0, 1, 2, 3, 4, 5, 6, ADDED, 7],
        widths: vec![
            62.0, 150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 125.0, 300.0,
        ],
        visible: vec![true; 10],
        sort: None,
        auto: Vec::new(),
    };
    let mut st = ListState::default();
    st.apply(old);
    assert_eq!(st.order, DEFAULT_ORDER.to_vec());
    assert!(st.widths[UPLOAD] > 0.0 && st.widths[PEERS] > 0.0 && st.widths[RATIO] > 0.0);
    // None of the torrent columns were in that layout, so all three get their defaults.
    assert_eq!(st.widths[UPLOAD], DEFAULT_WIDTHS[UPLOAD]);
    // A layout that names one column twice (and so misses another) is ignored whole.
    let bad = Layout {
        order: vec![SOURCE, 0, 1, 2, 3, 4, 5, 6, ADDED, 7, PEERS, PEERS],
        widths: vec![62.0; 12],
        visible: vec![true; 12],
        sort: None,
        auto: Vec::new(),
    };
    let mut st = ListState::default();
    st.apply(bad);
    assert_eq!(st.order, DEFAULT_ORDER.to_vec(), "the default stands");
}

/// A layout saved by 0.5.2 (12 slots: Peers at 10, Share ratio at 11, sorted by Peers) must
/// keep meaning what it meant: Peers is still Peers, with its own width and its sort. Upload
/// speed takes the new, free slot and gets its default.
#[test]
fn a_layout_saved_by_052_keeps_peers_as_peers() {
    let old = Layout {
        order: vec![SOURCE, 0, 1, 2, 3, 4, 5, PEERS, RATIO, 6, ADDED, 7],
        widths: vec![
            150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 300.0, 145.0, 62.0, 64.0, 92.0,
        ],
        visible: vec![true; 12],
        sort: Some((PEERS, true)),
        auto: Vec::new(),
    };
    let mut st = ListState::default();
    st.apply(old);
    assert_eq!(st.order, DEFAULT_ORDER.to_vec());
    assert_eq!(
        st.widths[PEERS], 64.0,
        "Peers keeps the width 0.5.2 saved for it"
    );
    assert_eq!(st.widths[RATIO], 92.0, "Share ratio keeps its own");
    assert_eq!(
        st.widths[UPLOAD], DEFAULT_WIDTHS[UPLOAD],
        "the new slot gets its default"
    );
    assert_eq!(
        st.sort,
        Some((PEERS, true)),
        "a list sorted by Peers is still sorted by Peers"
    );
    assert_eq!(st.widths[SOURCE], 62.0, "the saved widths stay");
    assert_eq!(st.widths[ADDED], 145.0);
}

/// The lead's finding: the default list showed thirteen columns, the torrent ones empty for
/// every web download. IDM's calm set by default; the torrent columns in the Torrents view.
#[test]
fn the_default_columns_are_idms_and_torrent_ones_follow_the_view() {
    let mut st = ListState::default();
    assert_eq!(st.shown(), [0, 1, 2, 3, 4, 5, 6, 7]);
    st.torrent_view = true;
    assert_eq!(st.shown(), [0, 1, 2, 3, 4, 5, UPLOAD, PEERS, RATIO, 6, 7]);
    // Hidden in the Torrents view: the person's choice, in every view from then on.
    st.set_visible(PEERS, false);
    assert!(!st.is_shown(PEERS));
    st.torrent_view = false;
    assert!(!st.is_shown(PEERS));
    // Shown elsewhere: shown everywhere; the other two still follow the view.
    st.set_visible(RATIO, true);
    assert!(st.is_shown(RATIO) && !st.is_shown(UPLOAD));
    // Kept with the list.
    let mut back = ListState::default();
    back.apply(st.layout());
    assert_eq!((back.visible, back.auto), (st.visible, st.auto));
    // Reset: today's defaults, the torrent columns following the view again.
    st.reset_columns();
    assert_eq!((st.visible, st.auto), (DEFAULT_VISIBLE, DEFAULT_AUTO));
}

/// Who gets the new defaults: a layout the person never changed (0.6.5's own: every column
/// shown at its first width, in the first order; sorting doesn't count) does; one they
/// changed (a width, the order, a column hidden) keeps theirs, every column as it showed.
#[test]
fn untouched_layouts_get_the_new_defaults_changed_ones_stay() {
    let v065 = Layout {
        order: DEFAULT_ORDER.to_vec(),
        widths: DEFAULT_WIDTHS.to_vec(),
        visible: vec![true; COLS],
        sort: Some((2, true)),
        auto: Vec::new(),
    };
    let mut st = ListState::default();
    st.apply(v065.clone());
    assert_eq!((st.visible, st.auto), (DEFAULT_VISIBLE, DEFAULT_AUTO));
    assert_eq!(st.sort, Some((2, true)), "its sort stays");
    // An older list, before Source and the torrent columns (Added 125 wide then).
    let older = Layout {
        order: vec![0, 1, 2, 3, 4, 5, 6, ADDED, 7],
        widths: vec![150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 200.0, 125.0],
        visible: vec![true; 9],
        sort: None,
        auto: Vec::new(),
    };
    let mut st = ListState::default();
    st.apply(older);
    assert_eq!(st.shown(), [0, 1, 2, 3, 4, 5, 6, 7]);
    // Changed: a width, the order, a column hidden. Each keeps every column as it was.
    let mut wider = v065.clone();
    wider.widths[0] = 260.0;
    let mut moved = v065.clone();
    moved.order.swap(1, 2);
    let mut hidden = v065.clone();
    hidden.visible[4] = false;
    for l in [wider, moved, hidden.clone()] {
        let mut st = ListState::default();
        st.apply(l.clone());
        assert!(st.auto.iter().all(|a| !a), "nothing follows the view");
        assert_eq!(st.visible.to_vec(), l.visible);
        assert!(st.is_shown(SOURCE) && st.is_shown(PEERS));
    }
    // A layout this version saved says itself what follows the view: kept as it is.
    let mut st = ListState::default();
    st.apply(hidden);
    let saved = st.layout();
    let mut back = ListState::default();
    back.apply(saved);
    assert_eq!((back.visible, back.auto), (st.visible, st.auto));
}

/// The owner's request: no funnel at rest, the title first. The funnel shows under the
/// pointer or on a filtered column; what gives way when room lacks: a funnel only hovered,
/// then the sort arrow, then a filtered column's funnel; the title is cut only after.
#[test]
fn header_parts_give_the_title_the_room_first() {
    let title = 50.0;
    let roomy = 120.0;
    // At rest: the title alone, or with its arrow on the sorted column.
    assert_eq!(
        header_parts(roomy, title, false, false, false),
        HeaderParts {
            funnel: false,
            arrow: false
        }
    );
    assert_eq!(
        header_parts(roomy, title, true, false, false),
        HeaderParts {
            funnel: false,
            arrow: true
        }
    );
    // Under the pointer, or filtered: the funnel too.
    assert_eq!(
        header_parts(roomy, title, true, false, true),
        HeaderParts {
            funnel: true,
            arrow: true
        }
    );
    assert_eq!(
        header_parts(roomy, title, false, true, false),
        HeaderParts {
            funnel: true,
            arrow: false
        }
    );
    // Room for the title and one part: a hovered funnel gives way to the arrow; a filtered
    // column's funnel stays and the arrow goes.
    let one = title + HEADER_PAD + PART_W;
    assert_eq!(
        header_parts(one, title, true, false, true),
        HeaderParts {
            funnel: false,
            arrow: true
        }
    );
    assert_eq!(
        header_parts(one, title, true, true, false),
        HeaderParts {
            funnel: true,
            arrow: false
        }
    );
    // Room for the title alone: nothing beside it; never over it.
    let bare = title + HEADER_PAD;
    assert_eq!(
        header_parts(bare, title, true, true, true),
        HeaderParts {
            funnel: false,
            arrow: false
        }
    );
    // A drag can't make a column unreadable: each has its least width.
    assert!((0..COLS).all(|c| min_width(c) >= 20.0));
    assert!(min_width(0) >= 60.0);
}
