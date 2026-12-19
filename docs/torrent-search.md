# Torrent search

The **Search** node in the categories tree, under **Library**, searches torrents DDM found on the
public BitTorrent DHT. They are kept on your computer and searched there: results show as you
type, filtered and sorted as you like, and one click opens a result in **Add torrent** or plays it
with **Watch now**. If you like, it also asks your own Torznab indexer and the Internet Archive
([Sources beyond the DHT](#sources-beyond-the-dht)).

It is off until you turn it on. Nothing is asked of the network before, and nothing shows until
you type a search.

## What it does

BitTorrent's DHT is the network your torrents use to find peers without a tracker. Its nodes can
say which torrents they track (BEP 51), and a torrent's peers give its name and files (BEP 9).
While **Look for torrents in the background** is on, DDM:

- asks node after node for samples of the torrents they track, eight at a time, the nodes that
  track the most torrents first (they are saved, and asked first at the next start);
- answers other nodes as any BitTorrent client's DHT node does, so the DHT's own traffic passes
  by it: the torrents nodes ask for and announce are heard as they go by. A torrent announced to
  it is fetched straight from the peer that announced it, with no question to any node;
- gets each new torrent's name and files from its peers, as many torrents at once as the share
  keeps busy (eight at 16 KB/s, more as it grows). A torrent no peer gave is tried again later,
  from another node, up to three times; a peer that can't be reached isn't asked again for half
  an hour;
- keeps what it finds in an index on your computer (`search\index.sqlite` in DDM's data folder).

It reads only the start of each torrent's metadata, as far as its names go (a third of torrents
fit whole in it, and are checked against their hash); a torrent you add gets its whole metadata
from its peers, checked, before anything downloads.

DDM hosts nothing and shares no index. Its DHT node keeps what nodes announce to it for half an
hour, in memory, as every BitTorrent client's does (peers' addresses, never any part of a
torrent), and answers within the search's share of the connection, never more than 60 times a
second. It has one node id, its own. It shows what the DHT has; some of it may be unlawful to
download where you live, and what you download is your choice.

### What to expect

The DHT knows torrents by their hash only: it can't be asked for words. So a search finds what DDM
has seen so far, and the index grows while the search is on. Measured on a slow line (0.1 to
0.6 MB/s), at the default 16 KB/s:

| | |
|---|---|
| Torrents found | about 400 to 550 an hour at 16 KB/s, about 1,600 an hour while the line is idle (64 KB/s); see the table below |
| Data used | 100 to 140 KB per torrent, three quarters of it finding the torrent's peers: at most 1.4 GB a day at 16 KB/s (more while the line is idle, below) |
| Processor | about 2% of one core |
| Memory | about 10 MB |
| Disk | under 400 bytes per torrent in the index: a million take some 394 MB, the 256 MB it is given at first hold about 650,000 |

Twenty minutes of each on that line (`cargo run -p mdm-search --example measure`; `--walkers 2
--serve 0 --fixed` crawls as DDM 2.2 did):

| | DDM 2.2's crawl, 16 KB/s | Now, 16 KB/s | Now, 64 KB/s (idle line) |
|---|---|---|---|
| Torrents an hour | 555 | 408 to 540 | 1,586 |
| Share used | 15.4 KB/s | 14.4 to 15.4 KB/s | 61.8 KB/s |
| New hashes an hour | 7,680 | 7,570 to 8,250 | 31,260 |

At 16 KB/s the share, not the crawl, sets the pace: each torrent costs about as much to find
either way (the runs differ with the hour's DHT). With a fixed number of fetches, as in 2.2, a
bigger share went mostly unused (a 64 KB/s run used 19 KB/s and found 609 an hour, all its
fetches busy); now the fetches follow the share, and four times the share finds nearly three
times as many as 2.2 did (1,586 an hour against 555). Hearing the
DHT's own traffic adds more the longer DDM's node is up, as other nodes learn of it.

What the DHT holds is mostly what is popular there; open films, Linux distributions and
public-domain works are a small part of it, and can take days to turn up. A torrent you have the
magnet link or hash of is found at once: paste it in the search box.

### More while the line is idle

When no download has run for two minutes (and the connection isn't metered, nor the data plan's
cap reached), the search's share grows a step each minute up to four times the share you set,
and falls back the moment a download starts. The status line says when it does ("up to 64 KB/s
while the line is idle"). Untick **Use up to 4 times as much while the line is idle** in its
settings to keep it at the share set.

### The index

Each torrent takes a few hundred bytes: its name, the names and sizes of its first files (what a
search needs, and what its details show at once), its size, type and file count, when it was
found and last seen, how often nodes named it, and its swarm when last checked. The full-text
index keeps each word once, no positions: phrases are checked on the results. When you open a
result whose torrent has more files, the whole list comes from its peers.

Measured with a million made-up torrents of the DHT's shape (most of one file, a few of hundreds)
on this computer (`crates/search/src/index/bench.rs`):

| | DDM 2.2 | Now |
|---|---|---|
| Bytes per torrent | 3,119 | 394 |
| A million torrents | 3.1 GB | 394 MB |
| A rare word | 1 ms (200,000 torrents) | 0.7 ms (a million) |
| Two words | 34 ms (200,000) | 17 ms (a million) |
| A word being typed ("lar") | 289 ms (200,000) | 9 ms (a million) |
| A common word, in a third of all torrents | 306 ms (200,000) | 11 ms (a million) |
| A release tag (`1080p`) | 166 ms (200,000) | 12 ms (a million) |
| Two tags (`2160p bluray`) | 97 ms (200,000) | 28 ms (a million) |
| A phrase (`"web dl"`) | 179 ms (200,000) | 30 ms (a million) |

When the index is full, dead torrents (a swarm checked and found empty) make room first, then the
stalest: seen longest ago, each time a node named it again counting for six hours.

## Searching

Type words: every word must be in the torrent's name or one of its first files' names (accents,
case and dots don't matter, and the last word matches as you type it). Put a phrase in quotes
(`"tears of steel"`) and leave words out with a minus (`sintel -trailer`). Chinese, Japanese and
Thai are found inside names.

The best matches come first: the name holding every word, in the order typed, then how often the
DHT named the torrent and how many share it. For a word found in a good share of the index
(`1080p`), the results are ranked among the newest matches; add a word to narrow them. Click a
column's title to sort by **Name**, **Size**, **Seeds** or when it was **Found**; click it again
to turn the order around. The filters under the box keep one type (video, audio, software, books
and documents, pictures, archives), a size and how recently it was found. Adult content is left
out unless you turn **Show adult content in results** on.

While the search is on, new matches join the results as they are found.

### When there are no results

The Search says what is going on, and what to do:

- **Looking for torrents is off**: what the index holds (you can still search it), and
  **Turn on**.
- **Looking for torrents...**: the index is still empty, and why (joining the DHT, waiting for
  your downloads, a metered connection).
- **Type a name to search**: how many torrents the index holds and how many it finds an hour,
  with **Look for more** (ten minutes at the speed set).
- **No DHT node answers**: no internet, or a firewall blocks BitTorrent's UDP traffic.
- **Nothing found**: what to try (fewer or shorter words, another spelling, **Show everything**
  when filters hide results), what the other sources said, and **Look for more**.

### A result

Select a result to see its details beside the list:

- its name, then **Add torrent...** (or double-click, or **Enter**), **Watch now** (plays it at
  once in the Dannex Player without saving it, once its files are there) and **Copy magnet
  link**, always at the top;
- its type, size and file count;
- what its name says: the picture's quality (2160p, 1080p...), where it comes from (Blu-ray, web,
  TV, DVD; a copy filmed in a cinema is marked), codec and HDR, sound, languages, subtitles,
  season and episode;
- how many share it (seeds in green, few in amber, as the DHT estimated it and how long ago:
  **Check now** asks again), when it was found and how often nodes named it since. Torrents found
  on the DHT name no tracker: their peers come from the DHT;
- its files as a tree, each folder with the size of what it holds (click its arrow to close it).
  When the index keeps only its first files, the whole list is asked of its peers, and the pane
  says so while it comes.

Right-click a result for the same, **Check seeds now**, and **Watch later**, which puts it in the
list of that name on the [Movies](movies.md) page.

A film's or a series' details can show its picture and story: click **Show its picture and story**.
DDM then asks The Movie Database for that title and year, and nothing else about the torrent is
sent ([Movies](movies.md)).

### Saved searches

Nothing found yet, or waiting for something new? Search for it and tick **Tell me about new ones**
beside the filters. DDM looks for those words (with the filters you chose) in what it finds from
then on, and tells you with a notification when there is something new. It only tells you: nothing
is added or downloaded by itself.

Your saved searches are listed on the Search's first page (clear the box to see it), each with how
many new torrents it has. Click one to see them, or its cross to stop. They need the look for
torrents on, and ask nothing of the network: they read the index on your computer.

## Sources beyond the DHT

Off until you choose them, in the Search's settings under **Also search**. They are asked beside
the index when you search; their results join the index's, each marked with where it came from.
DDM only asks them what you typed.

- **The Internet Archive (public domain and open works)**: its public search, for films, music,
  books, programs and pictures that are free to share; each result is the item's own torrent,
  with the Archive's web seeds.
- **Your own Torznab indexer**: Jackett or Prowlarr, which you run. Give its name, its Torznab
  feed's address (Jackett's **Copy Torznab Feed**, Prowlarr's indexer feed) and its API key; the
  key is kept in the system's keychain, as DDM's other passwords. Tick or untick each one, or
  **Remove** it.

## From your phone

A phone paired with DDM ([Control DDM from your phone](remote-control.md)) searches the same index
and adds a result with its magnet link, wherever it reaches DDM from (your home network, or a VPN
to it). Its Search tab says which computer it searches, and what each answer means: the index
still growing (how many torrents so far, how many an hour), nothing found (what to try, Look for
more), the computer away (asked again by itself). While torrent search is off on the computer,
**Ask it to turn it on** shows a question on the computer's screen (**Turn on**, **Not now**): the
phone never turns it on itself. The steps to do it at the computer are shown too.

DDM run as a server ([server.md](server.md)) looks for torrents too while torrent search is on in
its settings.

## Settings

The **Settings...** link at the bottom of the Search (or the Search node's right-click menu) opens
its page:

- **Turn on** / **Turn off**: looking for torrents in the background. The Search node's
  right-click menu has the same switch.
- **Use at most this much of the connection**: the search's share, sent and received together
  (16 KB/s at first). The page says what that is in a day.
- **Keep the index under**: its most room on the disk (256 MB at first). The page says what the
  index holds and about how many more torrents fit.
- **Go on while downloads run**: off at first, so the search waits while any download runs and
  your downloads keep the whole connection.
- **Show adult content in results**.
- **Use up to 4 times as much while the line is idle**: on at first.
- **Clear the index** forgets every torrent found (click it twice).
- **Also search**: the Internet Archive, and your own Torznab indexers.

The search always waits on a metered connection and when the data plan's cap is reached
(**Scheduler → Data plan**), and its traffic counts in the data plan with your torrents'. It
stops when DDM closes and goes on where it was at the next start, its index, its node and the
DHT's nodes it knew kept.
