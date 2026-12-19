# DDM's changes to librqbit

This is librqbit 9.1.0 from `github.com/anefzaoui/rqbit` at 088b5c9, a fork of ikatson/rqbit,
copied here so that Dannex Download Manager can change how it streams and how it treats peers.
Its sister crates are beside it, from the same commit (`vendor/librqbit-bencode`, `-buffers`,
`-clone-to-owned`, `-core`, `-dht`, `-lsd`, `-peer-protocol`, `-sha1-wrapper`, `-tracker-comms` and
`-upnp`). Its web UI, examples and benchmarks are left out. Every change of DDM's carries a `DDM`
comment. It is librqbit's code under its Apache-2.0 licence (`LICENSE`), outside DDM's workspace
and its lints (`unsafe_code` among them), built as the dependency it was.

What the fork adds to ikatson/rqbit, in short: per-torrent rate limits, magnet lookup progress,
`bind_ip`, the HTTP clients' configuration, filters for peers and UDP trackers, the DHT bootstrap
fix, protocol encryption (`mse.rs`), web seeds (which DDM serves itself), file priorities, dead
peers dialled again when the network comes back (`net_watch.rs`), files made at their first write
and opened only while used, within a budget (`storage/filesystem/open_files.rs`), closed at a pause
and read-only once whole, plain names for what a disk can't hold, and bounds on what a torrent, a
magnet link, a tracker or a peer may ask for.

## Streaming

- **The piece a stream waits for comes from several peers at once** (`piece_tracker.rs`:
  `try_help`, `InflightPiece::helpers`; `torrent_state/live/mod.rs`: the chunk requests). The first
  `URGENT_PIECES` (3) pieces streams wait for, once in flight at one peer for `HELP_AFTER`
  (500 ms), take up to `MAX_HELPERS` (2) more peers. The first helper asks for the piece's chunks
  from its end, the second from its middle, both backwards, while its owner goes forwards, so they
  meet instead of asking for the same chunks. A chunk any of them already brought isn't asked for
  again, and a peer stops asking once the piece is done or no longer its to fetch. Helpers' chunks
  are written as the owner's are. A helper that goes leaves the piece to its owner, an owner that
  goes leaves it to its first helper; a steal leaves the new owner alone with it. Before, a piece
  was fetched by one peer only, so a stream's next piece came at that one peer's speed.
- **No piece fetched twice over** (`torrent_state/live/mod.rs`: `write_to_disk`;
  `LivePeerState::cancel_inflight_request`). When one of a shared piece's peers brings a chunk,
  the others that asked for it get a cancel; when the piece is complete, the rest of their
  requests for it are cancelled. Their request slots free at once.
- **A slow peer leaves a stream's next pieces to faster peers** (`PieceTracker::acquire_piece`).
  In order, a peer much slower than the fastest takes the `skip`-th piece streams wait for (or
  the last one it can), as it already did for the queued pieces; before, any peer took the next
  one, and a stream waited on the slowest peer it met.
- **A file's end right after its first piece** (`torrent_state/streaming.rs`: `TAIL`,
  `StreamState::queue`). A stream asks for the piece it reads, then the file's last 2 MiB when its
  32 MiB window doesn't reach them, then the rest of the window. An MP4 whose index wasn't moved to
  its start keeps it at the end, an MKV its cues; a player reads both as it opens the file.
- **Short queues while a file is streamed** (`torrent_state/live/mod.rs`:
  `stream_request_window`). Each peer's requests are held to about 2 s of what it sends (from its
  average piece time), 8 at least, instead of 128 (2 MiB) whatever its speed: at a slow peer the
  piece a stream wanted next, or after a seek, waited behind 2 MiB of others. Downloads that
  nothing streams keep librqbit's window.
- **A waiting stream first** (`TorrentStreams::iter_next_pieces`). The streams a read waits on
  (their player has stopped) come before the others; before, the streams' order was shuffled each
  time.
- **Minutes ahead, not a fixed 32 MiB** (`torrent_state/streaming.rs`: `window`). A stream's
  pieces are asked for a fortieth of its file ahead, 32 to 512 MiB: 32 MiB are three seconds of a
  4K film, and past them its peers were asked for the file's start.
- **Only pieces not yet had count as urgent** (`PieceTracker::acquire_piece`).

## Peers

- **A peer that failed is tried again after 2 s, then 12, 72...**
  (`torrent_state/live/peer/stats/atomic.rs`), instead of 10 s, 60, 360. In a small swarm a peer
  whose first try failed (a lost packet, a busy peer) held a magnet's file list or a stream's
  first piece up for 10 s. Only the first try is quicker: each try holds one of the torrent's peer
  slots for up to the connect timeout, and 2 s, 6, 18 kept new peers of a large swarm waiting.

- **A plain connection from this computer is let in when encryption is required**
  (`session.rs`: `is_this_computer`). DDM's own web seeds connect so; it never leaves the computer.

## Names

- **Names that clash are numbered** (`librqbit-core/src/torrent_metainfo.rs`: `numbered`). Two files
  of one name once made plain, two that differ only by letter case on Windows and macOS, or a file
  with a folder's name: the later one becomes `name (2).ext`, and the torrent downloads. Before, it
  was refused whole.

## Measured

`cargo run -p mdm-torrent --example stream_probe` (a swarm on loopback: six seeders at 700, 450,
300, 200, 150 and 100 KB/s, a 200 MiB file in 1 MiB pieces; each run from a fresh session; debug
builds, 2026-12-15, while other builds shared the computer). The middle run, and in brackets the
slowest tenth, of 9 runs with 694291b and 24 with these changes:

| engine | first bytes | the file's last MiB | first 8 MiB | 2 MiB after a jump to the middle |
|---|---|---|---|---|
| 694291b | 4.2 s (9.3 s) | 12.7 s (19.5 s) | 19.5 s (19.5 s) | 6.8 s (10.2 s) |
| with these changes | 2.5 s (4.2 s) | 4.1 s (5.4 s) | 10.2 s (11.8 s) | 4.2 s (6.5 s) |
On the internet, downloading a public Linux image's torrent (no stream, so only the quicker
retry of failed peers applies; four runs each, the order alternated) brought 33 MB in 45 s with
these changes and 32 MB without: the same within the swarm's noise. The time to its file list
varied from 7 s to 42 s with either, none of these changes taking part in it.

## Tests

The workspace leaves `vendor/` out (it isn't linted as DDM's own), and cargo tests only its
members. To run these tests, copy `vendor/librqbit*` into a workspace of their own with the root
Cargo.toml's `librqbit*` patches and the root Cargo.lock, then `cargo test -p librqbit --lib --
piece_tracker:: torrent_state::streaming:: mse::` and `cargo test -p librqbit-core` (none of these
opens a socket; librqbit's session tests listen on every address, and Windows Firewall asks about
each new test program that does). DDM's own tests of the torrent engine are in `crates/torrent`.
