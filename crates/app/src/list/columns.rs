//! The columns: their fixed data slots and titles, Arrange files' orders without a column of
//! their own, IDM's defaults (widths, order, which show) and how narrow each may get.

/// Columns, by their fixed data slot in [`Row::cells`]: IDM's eight, then the user's additions:
/// "Added" (2026-10-30: when the download was added; sorts in order of addition), "Source"
/// (D-014: a Web or Torrent chip, first by default), and a torrent's "Peers" and "Share ratio"
/// (#357: how many peers it has connected and what it has given back). "Upload speed" (#357: what
/// it sends), then a file's "Length", "Average speed", "Saved to" and "State": a saved layout is
/// indexed by slot, so a new column comes last and never takes a slot an older build already meant
/// something else by.
///
/// [`Row::cells`]: super::Row::cells
pub const COLS: usize = 17;
pub const TITLES: [&str; COLS] = [
    "File Name",
    // i18n: column title: one letter for Queue (the column is narrow)
    "Q",
    // i18n: noun: the file's size
    "Size",
    // i18n: noun: the download's state or progress
    "Status",
    "Time left",
    "Transfer rate",
    "Last Try Date",
    // i18n: noun: the download's description
    "Description",
    // i18n: past participle: when the download was added
    "Added",
    // i18n: noun: where the download comes from (Web or Torrent)
    "Source",
    // i18n: column title: how many peers a torrent is connected to now (seeders and leechers)
    "Peers",
    // i18n: column title: what a torrent has sent to peers against what it took
    "Share ratio",
    // i18n: column title: what a torrent sends to peers, bytes per second
    "Upload speed",
    // i18n: column title: how long a video or a song plays
    "Length",
    // i18n: column title: a download's average speed, from its start to its end
    "Average speed",
    // i18n: column title: the folder a download's file is in
    "Saved to",
    // i18n: column title over small pictures (an arrow, a tick, a cross): how the download stands
    "State",
];

/// Column `col`'s whole name, as the menus, Choose columns and a narrow title's tip say it: its
/// title, but the one-letter Q by its word, and State apart from Status (one word in German, in
/// French and in most languages).
pub fn whole_name(col: usize) -> &'static str {
    match col {
        // i18n: the narrow "Q" column's whole name (its title's tooltip, the list of columns)
        1 => crate::i18n::tc("column", "Queue"),
        // i18n: the whole name of the "State" column, small pictures (an arrow, a tick, a cross) that show how a download stands; "Status" is another column, in words
        STATE => crate::i18n::tc("column", "Status icon"),
        _ => crate::i18n::tc("column", TITLES[col]),
    }
}

/// View → Arrange files' orders that have no column of their own: by the folder a download is
/// saved in, by its Referer, by the web page it belongs to. Sort slots after the columns' (a
/// layout saved with one reads as unsorted in a DDM from before them).
pub const BY_SAVE_PATH: usize = 100;
pub const BY_REFERER: usize = 101;
pub const BY_PAGE: usize = 102;

/// A sort slot the list knows: a column's, or one of Arrange files' own.
pub fn sort_slot(col: usize) -> bool {
    col < COLS || (BY_SAVE_PATH..=BY_PAGE).contains(&col)
}

/// The "Added" column's data slot.
pub const ADDED: usize = 8;
/// The "Source" column's data slot: its cell is "Web" or "Torrent", painted as a chip.
pub const SOURCE: usize = 9;
/// The "Peers" column's data slot (a torrent's connected peers; blank for anything else).
pub const PEERS: usize = 10;
/// The "Share ratio" column's data slot (a torrent's sent over taken; blank otherwise).
pub const RATIO: usize = 11;
/// The "Upload speed" column's data slot (what a torrent sends; blank for anything else). The
/// last slot, so a layout saved before it existed still means what it meant.
pub const UPLOAD: usize = 12;
/// The "Length" column's data slot: how long a video or a song plays (app/lengths.rs).
pub const LENGTH: usize = 13;
/// The "Average speed" column's data slot (`Item::spent`).
pub const AVERAGE: usize = 14;
/// The "Saved to" column's data slot: the folder the file is in.
pub const SAVED_TO: usize = 15;
/// The "State" column's data slot: a small picture of the Status filter's value (mark.rs).
pub const STATE: usize = 16;

/// IDM's default column widths (and ours for Added, room for a 12-hour clock's
/// `Oct 28 9:05:01 AM 2026`, Source, a torrent's three and the last four).
pub const DEFAULT_WIDTHS: [f32; COLS] = [
    150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 200.0, 145.0, 62.0, 64.0, 92.0, 100.0, 62.0, 100.0,
    200.0, 44.0,
];
/// Default display order: Source and State first, then IDM's, with each of ours beside the column
/// it goes with (Length after Size, a torrent's three and Average speed after the rate, Added and
/// Saved to after Last Try Date).
pub const DEFAULT_ORDER: [usize; COLS] = [
    SOURCE, STATE, 0, 1, 2, LENGTH, 3, 4, 5, UPLOAD, PEERS, RATIO, AVERAGE, 6, ADDED, SAVED_TO, 7,
];
/// The columns shown by default: IDM's own set (File Name, Q, Size, Status, Time left, Transfer
/// rate, Last Try Date, Description). Ours are offered (the header's menu, the Columns window),
/// off; the torrent columns follow the view ([`DEFAULT_AUTO`]).
pub const DEFAULT_VISIBLE: [bool; COLS] = [
    true, true, true, true, true, true, true, true, false, false, false, false, false, false,
    false, false, false,
];
/// The columns that follow the view by default: Peers, Share ratio and Upload speed show in the
/// Torrents category's view, empty as they are for every web download elsewhere, until the
/// person shows or hides one (from then on it is theirs, in every view).
pub const DEFAULT_AUTO: [bool; COLS] = [
    false, false, false, false, false, false, false, false, false, false, true, true, true, false,
    false, false, false,
];

const MIN_WIDTH: f32 = 16.0;

/// The narrowest column `col` may be dragged to (its divider snaps there): enough for its icon
/// (Q), its chip's start (Source), or the start of a title and "..."; never unreadable or gone.
pub fn min_width(col: usize) -> f32 {
    match col {
        1 => DEFAULT_WIDTHS[1],
        STATE => 20.0,
        0 => 60.0,
        SOURCE => 40.0,
        _ => 36.0,
    }
    .max(MIN_WIDTH)
}
