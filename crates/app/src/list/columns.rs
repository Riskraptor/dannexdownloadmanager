//! The columns: their fixed data slots and titles, Arrange files' orders without a column of
//! their own, IDM's defaults (widths, order, which show) and how narrow each may get.

/// Columns, by their fixed data slot in [`Row::cells`]: IDM's eight, then the user's additions:
/// "Added" (2026-10-30: when the download was added; sorts in order of addition), "Source"
/// (D-014: a Web or Torrent chip, first by default), and a torrent's "Peers" and "Share ratio"
/// (#357: how many peers it has connected and what it has given back). "Upload speed" (#357: what
/// it sends) is the last slot: a saved layout is indexed by slot, so it must not take a slot an
/// older build already meant something else by.
///
/// [`Row::cells`]: super::Row::cells
pub const COLS: usize = 13;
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
];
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

/// IDM's default column widths (and ours for Added, room for a 12-hour clock's
/// `Oct 28 9:05:01 AM 2026`, Source, Peers, Share ratio and Upload speed).
pub const DEFAULT_WIDTHS: [f32; COLS] = [
    150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 200.0, 145.0, 62.0, 64.0, 92.0, 100.0,
];
/// Default display order: Source first, then IDM's, a torrent's three columns after its rate, and
/// Added after Last Try Date.
pub const DEFAULT_ORDER: [usize; COLS] =
    [SOURCE, 0, 1, 2, 3, 4, 5, UPLOAD, PEERS, RATIO, 6, ADDED, 7];
/// The columns shown by default: IDM's own set (File Name, Q, Size, Status, Time left, Transfer
/// rate, Last Try Date, Description). Added and Source are offered (the header's menu, the
/// Columns window), off; the torrent columns follow the view ([`DEFAULT_AUTO`]).
pub const DEFAULT_VISIBLE: [bool; COLS] = [
    true, true, true, true, true, true, true, true, false, false, false, false, false,
];
/// The columns that follow the view by default: Peers, Share ratio and Upload speed show in the
/// Torrents category's view, empty as they are for every web download elsewhere, until the
/// person shows or hides one (from then on it is theirs, in every view).
pub const DEFAULT_AUTO: [bool; COLS] = [
    false, false, false, false, false, false, false, false, false, false, true, true, true,
];

const MIN_WIDTH: f32 = 16.0;

/// The narrowest column `col` may be dragged to (its divider snaps there): enough for its icon
/// (Q), its chip's start (Source), or the start of a title and "..."; never unreadable or gone.
pub fn min_width(col: usize) -> f32 {
    match col {
        1 => DEFAULT_WIDTHS[1],
        0 => 60.0,
        SOURCE => 40.0,
        _ => 36.0,
    }
    .max(MIN_WIDTH)
}
