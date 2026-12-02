# Torrent search

The **Search** node in the categories tree, under **Library**, searches torrents DDM found on the
public BitTorrent DHT. They are kept on your computer and searched there: results show as you
type, filtered and sorted as you like, and one click opens a result in **Add torrent** or plays it
with **Watch now**.

It is off until you turn it on. Nothing is asked of the network before, and nothing shows until
you type a search.

## What it does

BitTorrent's DHT is the network your torrents use to find peers without a tracker. Its nodes can
say which torrents they track (BEP 51), and a torrent's peers give its name and files (BEP 9).
While **Look for torrents in the background** is on, DDM asks node after node, gets each new
torrent's name and files from its peers and keeps them in an index on your computer
(`search\index.sqlite` in DDM's data folder). It reads only the start of each torrent's metadata,
as far as its names go (a third of torrents fit whole in it, and are checked against their hash);
a torrent you add gets its whole metadata from its peers, checked, before anything downloads.

DDM hosts nothing and shares nothing: it doesn't answer other computers' DHT questions (it joins
read-only, BEP 43), keeps no part of any torrent and gives its index to no one. It shows what the
DHT has; some of it may be unlawful to download where you live, and what you download is your
choice.

### What to expect

The DHT knows torrents by their hash only: it can't be asked for words. So a search finds what DDM
has seen so far, and the index grows while the search is on. Measured on a slow line (0.1 to
0.6 MB/s), at the default 16 KB/s:

| | |
|---|---|
| Torrents found | about 500 an hour (some 12,000 a day if left on); about 700 at 18 KB/s |
| Data used | about 100 KB per torrent, three quarters of it finding the torrent's peers: at most 1.4 GB a day at 16 KB/s |
| Processor | about 2% of one core |
| Memory | about 10 MB |
| Disk | about 5 KB per torrent in the index: 1 GB holds some 200,000 |

What the DHT holds is mostly what is popular there; open films, Linux distributions and
public-domain works are a small part of it, and can take days to turn up. A torrent you have the
magnet link or hash of is found at once: paste it in the search box.

## Searching

Type words: every word must be in the torrent's name or one of its files' names (accents, case
and dots don't matter, and the last word matches as you type it). Put a phrase in quotes
(`"tears of steel"`) and leave words out with a minus (`sintel -trailer`). Chinese, Japanese and
Thai are found inside names.

The best matches come first: the name holding every word, then how often the DHT named the
torrent and how many share it. Click a column's title to sort by **Name**, **Size**, **Seeds** or
when it was **Found**; click it again to turn the order around. The filters under the box keep
one type (video, audio, software, books and documents, pictures, archives), a size and how
recently it was found. Adult content is left out unless you turn **Show adult content in
results** on.

While the search is on, new matches join the results as they are found. When nothing matches,
**Look for more** looks at more of the DHT for ten minutes, within the speed you set.

### A result

Select a result to see its details beside the list: its type, size and files, how many share it
(as the DHT estimated it: **Check now** asks again), when it was found and how often the DHT named
it since. Torrents found on the DHT name no tracker: their peers come from the DHT.

- **Add torrent...** (or double-click, or **Enter**) opens Add torrent with it, where you choose
  its files and folder as for any magnet link.
- **Watch now** plays it at once in the Dannex Player without saving it, as Add torrent's Watch
  now does, once its files are there (for a torrent with a video or music file).
- **Copy magnet link** copies its magnet link.

Right-click a result for the same, and **Check seeds now**.

## From your phone

A phone paired with DDM ([Control DDM from your phone](remote-control.md)) searches the same index
and adds a result with its magnet link, wherever it reaches DDM from (your home network, or a VPN
to it). DDM run as a server ([server.md](server.md)) looks for torrents too while torrent search
is on in its settings.

## Settings

The **Settings...** link at the bottom of the Search (or the Search node's right-click menu) opens
its page:

- **Turn on** / **Turn off**: looking for torrents in the background. The Search node's
  right-click menu has the same switch.
- **Use at most this much of the connection**: the search's share, sent and received together
  (16 KB/s at first). The page says what that is in a day.
- **Keep the index under**: its most room on the disk (1 GB at first); the torrents seen longest
  ago make room for new ones.
- **Go on while downloads run**: off at first, so the search waits while any download runs and
  your downloads keep the whole connection.
- **Show adult content in results**.
- **Clear the index** forgets every torrent found (click it twice).

The search always waits on a metered connection and when the data plan's cap is reached
(**Scheduler → Data plan**), and its traffic counts in the data plan with your torrents'. It stops
when DDM closes and goes on where it was at the next start, its index and the DHT's nodes it knew
kept.
