# Torrents

[← Back to docs index](README.md)

DDM downloads BitTorrent files from magnet links and `.torrent` files. Torrents appear in the same list as other downloads, marked **Torrent** in the **Source** column, and can be queued and scheduled like them.

## Add a torrent

1. Click **Add Torrent** on the toolbar to choose a `.torrent` file. Or click the arrow next to it and choose **Open torrent file...** or **Add magnet link...** (also under **Tasks**).
2. **Add torrent** opens. Paste a magnet link into **Torrent**, or click **...** to choose a `.torrent` file, then click **Look up**.
3. DDM reads the torrent and shows its files as a folder tree. A `.torrent` file is read at once. A magnet link first has to get the file list from other peers, usually within seconds (or from torrent cache websites, when you turn that on in [Torrent settings](#torrent-settings)). While it waits, **Add torrent** shows how many peers it found, from the trackers, the DHT or your local network, and how many answered. After 30 seconds without the file list, it says what may be in the way: a link with no trackers while the DHT is off, a firewall, a VPN or a network that blocks BitTorrent, or peers that answer but don't have the file list themselves. After 3 minutes it stops and keeps showing what it found, with what to try; **Look up** asks again.
4. Untick the folders or files you don't want. **Type** says what each file is: a series' season and episode, a sample or an extra, subtitles and their language. A series' episodes are listed in order. **Select all** and **Select none** help with big torrents, and **Quick select** picks in one click: the videos only, the videos with their subtitles, one season, everything but the samples and extras, or the opposite of what is ticked. **Selected** shows how many files and how much data you picked, and how much space is free on the drive they go to.
5. Check **Save to**. **Files go to** shows the exact folder. Torrents have their own category, so by default this is `Downloads\Torrents`. If what you ticked doesn't fit on that drive, or a file is larger than a FAT32 drive takes (4 GB), the line above says so in red and **Download Now** waits until it fits: **Later** still adds the torrent, for once you've made room.
6. To save it under another name, change **Name**: the folder of a torrent of several files, or the file of a torrent of one. The line under it shows where the files will go.
7. To watch a video while it downloads, tick **Download in order** (see [Download in order](#download-in-order)).
8. Click **Download Now**, or **Later** to add it to the list without starting.

Adding several torrents at once? **Do the same for ... more torrents**, at the bottom, gives them all this one's folder and starts or leaves them as you do with this one, without asking again for each.

<!-- steps -->

1. ![Add torrent with a torrent's files as a folder tree, the folder they go to, and Download Now](images/help/torrent-add.webp)
   *Untick what you don't want, then Download Now.*
2. ![A torrent's progress window on its Files tab](images/help/torrent-files.webp)
   *Its progress window: each file and how much of it is here.*
3. ![The Pieces tab: a square for each piece, filled once it's here](images/help/torrent-pieces.webp)
   *Pieces: the torrent's map, filling in.*

A magnet link may name more than its torrent: peers to ask (`x.pe`), web servers that have its files (`ws`, see [Web seeds](#web-seeds)) and the files to download (`so`). DDM asks those peers first, which gets the file list even when there are no trackers and the DHT is off, downloads from those servers alongside the peers, and ticks only those files in **Add torrent**. For your safety it asks only peers on the internet, never an address on your computer or your local network. A BitTorrent v2-only torrent or link (`urn:btmh` without `urn:btih`) is refused at once, saying why; a hybrid v1 and v2 torrent works.

You can also paste a magnet link into **Add URL**, or drop a magnet link or a `.torrent` file on the drop target (**Tasks → Show drop target**). With **Options → General → Offer to download links copied to the clipboard** on, copying a magnet link opens **Add torrent** with it, as copying a `.torrent` file's address does, while `TORRENT` is in **Options → File types** (the switch **Take .torrent files from the browser, and copied magnet links** in [Torrent settings](#torrent-settings)). In the browser, right-click a magnet link and choose **Download with DDM**: **Add torrent** opens with it. With **Open magnet links and .torrent files with Dannex Download Manager** on in [Torrent settings](#torrent-settings), a plain click on a magnet link in a page does the same, at once and without the browser's question; a click with Shift, Ctrl or Alt held stays the browser's, as do magnet links on the sites you excluded. If a torrent is already in the list, DDM says so instead of adding it twice.

A `.torrent` file's web address works too: paste it into **Add URL** or **Torrent**, or let the browser hand the download over. DDM fetches the file, with the browser's cookies when the browser sent it, and **Add torrent** shows what it holds. The browser hands `.torrent` downloads over because `TORRENT` is in **Options → File types** (the same switch in [Torrent settings](#torrent-settings)). It's there by default; a list you had before this version keeps what it had, so add `TORRENT` to it yourself. **Download with DDM** on a link always hands it over. A command line with `/n` (silent) saves the `.torrent` file itself, like any file. DDM fetches at most 10 MB: anything bigger isn't a `.torrent` file.

Only the files you tick are downloaded. A torrent comes in pieces, and a piece can hold the end of one file and the start of the next: when you tick one of them and not the other, DDM keeps the bit of the unticked file in its own data folder, never in the torrent's folder. So no unticked file, nor a folder holding only unticked files, appears where your files go. Sizes, progress and **Done** count the ticked files only.

If some of the torrent's files are already in the folder, DDM asks before using them. **Yes** keeps them for the torrent: DDM checks them, keeps what matches the torrent and downloads the rest, which is how you continue a download started elsewhere or share files you already have. **No** (the default) goes back, so you can choose another folder and nothing of yours is overwritten.

DDM refuses a torrent with file names your system can't write safely, says which name, and writes nothing. What others can see, the network switches in **Torrent settings**, blocklists and proxies: [Torrents and your security](torrent-security.md).

### Long file names

The window is wide, and the names get most of it. A name that is still too long is cut in its middle, so you see its start and its end (an episode's number, the extension), and it shows whole, with its folders, when you point at it.

- **Widen the names:** drag the line between **Name** and **Type** in the list's header. Double-click it to fit the names shown. Each Add torrent you open afterwards keeps that width until DDM closes.
- **See a whole name:** click a file. Its whole path in the torrent shows under the list, with its size and what it is, on two lines if it needs them. Right-click it to copy it.

A torrent of thousands of files opens in a moment: DDM builds its tree once and draws only the rows you see.

## While it downloads

Double-click the torrent in the list to open its progress window. Besides the usual status, a torrent's window has five tabs:

- **Files** — each file, its size and how much of it is done. Files you unticked show **Skipped**. A long path is cut in its middle and shows whole when you point at it; **Torrent → Files...** in the list's right-click menu opens a wider window of them, with a box that finds files by name (**Ctrl+F**). Tick or untick a file's box to change what is downloaded, even while the torrent runs, or use **Quick select** at the end of the tabs, as in **Add torrent**. Right-click a file and choose **Download first** to get it before the others; a mark beside its name shows it. **Download** puts it back in its turn, **Don't download** leaves it out. At least one file stays ticked. A file you untick before any of its own data came leaves the folder; one partly or fully downloaded stays. If you untick everything still missing, the torrent finishes. If a finished torrent that isn't running gets a file back, it waits as stopped until you resume it, so nothing downloads unseen.
- **Peers** — the computers you are downloading from and sharing with, the busiest first: each one's country (its flag; point at it for the name), address, program and how it is connected when that isn't plain TCP (**uTP**, or through your proxy), how fast data comes from it and goes to it, and how much you received from it and sent to it.
- **Trackers** — the torrent's trackers, and what each one says of the swarm: **Status** (working, or why not), **Seeds** (peers that have the whole torrent), **Peers** (peers still downloading it) and **Done** (downloads it saw finish). DDM asks them when you open the tab, then at most every 5 minutes, as trackers ask programs to. With no trackers, peers come from the DHT and other peers.
- **Pieces** — a map of the torrent's pieces: there, partly there, or missing.
- **General** — the info hash, pieces, peers, how much was sent, the share ratio, how long it has been shared, the folder, and whether it is **Private** (its peers come from its trackers only: no DHT, no local network, no peer exchange). What was sent and the time shared add up over all of the torrent's runs: they don't start again at 0 after a pause or a restart of DDM.

The tabs stay once the torrent has finished, for as long as it is shared.

### Web seeds

Some torrents also name web servers that have their files (a `url-list`, "web seeds"): the
Internet Archive's torrents, many Linux distributions' and game patches'. DDM downloads from
them too, alongside the peers, and a torrent with no peer at all still comes whole from its web
seeds. Each web seed shows in the **Peers** tab as a peer on your own computer (`127.0.0.1`), and
its pieces are checked like any peer's: a server with a damaged copy can't spoil the file. A piece
a server has otherwise (its file changed since the torrent was made) is no longer asked of it, so
the rest comes at full speed. A server that fails is left alone for a while (at most a minute,
so one that works again is soon back; a server that sent pieces before it failed is asked again
after 2 seconds) while the torrent's next one is asked. Web seeds need **Accept incoming connections** in
**Torrent settings** (on unless you turned it off) and aren't used through a SOCKS5 proxy. A web
seed on your computer or your local network is never contacted, as for trackers. A magnet link's
web seeds (`ws=`) are used the same way once its file list has come. Not supported: the older
Hoffman-style `httpseeds` (BEP 17).

**Internet Archive items** are served mostly by the Archive itself, with few peers. A magnet
link to one with only its hash and name (as torrent search gives it) names neither the Archive's
web seed nor its trackers, so DDM adds them once the file list shows it is an Archive item (its
`<item>_meta.xml`). An item's few peers are often slow to send the file list, so DDM also asks
archive.org for the item's own torrent, alongside the peers, and uses it only if it is exactly
the torrent the link names: at once for a link that names the Archive's trackers or web seed,
and after 5 seconds without a file list for a link with no tracker and no web seed whose name
can be an Archive item's. Its file list then comes in seconds. Only the item's name goes to
archive.org, over HTTPS. The servers an item's own torrent names besides archive.org are where
its files were when the torrent was made; some no longer answer, and DDM asks archive.org first.
The Archive updates some files of an item (its metadata, its OCR text) after making the
torrent: those few may not finish from the Archive, the rest do.

The **Speed Limiter** tab of a torrent's window has, besides its download limit, **Limit uploading** to a speed of your choice. That limit is kept with the torrent: it applies again whenever the torrent runs or shares. A torrent can't be held under 16 KBytes/sec either way.

Under it, choose what this torrent does once it has finished, whatever Torrent settings say for the rest: **Share as Torrent settings say**, **Don't share once finished**, **Share until I stop it**, **Share up to this ratio** or **Share for these minutes**.

### When nobody is sharing it

A torrent that has received nothing for 3 minutes gives its place in the queue to the next download. It goes on looking for peers beside the queue, and takes a place again as soon as something comes. **Torrent settings → More...** can also give it more trackers to ask.

## Torrent commands

Right-click a torrent in the list and open **Torrent**:

- **Recheck files** — reads every piece of the torrent's files and checks it, for example after you moved files in or a disk had errors. A running torrent goes on afterwards and fetches what is missing. A stopped one stays stopped. Its event log says how much was found: a finished torrent with a damaged piece becomes stopped, and resuming it fetches the piece again.
- **Reannounce** — asks the torrent's trackers for peers again now, instead of waiting for their next round. It works while the torrent runs or is shared.
- **Trackers...** — the torrent's trackers, one address a line (`http`, `https` or `udp`): add some, change them, or take some out. They are kept with the torrent, and the **Trackers** tab shows them. A tracker on your computer or your local network is refused: DDM never contacts those ([why](torrent-security.md)).
- **Download in order** — downloads the torrent's files from their start (see below). Click it again to go back to the rarest pieces first.
- **First and last pieces first** — with **Download in order**, each file's first and last pieces come before the rest. It's on by default.
- **Files...** — the torrent's files in a window of their own, wider than the **Files** tab, to tick and untick them.
- **Copy magnet link** — copies a magnet link for the torrent, with its trackers.
- **Save .torrent file...** — saves the torrent's `.torrent` file where you choose, to keep it or open it on another computer. It works for a torrent added from a magnet link too.

Each command's outcome goes into the torrent's event log; hover its **Status** cell in the list to read it.

## Download in order

By default DDM downloads the pieces that the fewest peers have first, as BitTorrent programs usually do. That way a piece only one peer has is fetched before that peer leaves, and DDM can pass it on to others sooner. On DDM's test swarms it finished just as fast as downloading in order, and it was the only order that finished when a scarce piece's only holder left.

**Download in order** gets a file's start first instead, so you can watch a video while it downloads: open it in your player once the first part is in. Tick it in **Add torrent**, or choose **Torrent → Download in order** in the list's right-click menu, any time, even while it runs. The next pieces asked for follow the new order.

- With **First and last pieces first** (on by default), each file's last pieces come early too. Most video files keep their index at the end, and a player reads it before anything plays.
- Several files are downloaded one after another, sorted by name.
- Slower peers take pieces a little further on, so the start isn't waiting for them.

A torrent in order isn't faster to finish, and it helps the swarm less: use it for what you want to watch now.

### Play while downloading

To watch or listen right away, in the Dannex Player, click **Play while downloading** in a running torrent's progress window, or right-click the torrent and choose it, the menu's first item. DDM switches the torrent to **Download in order** with its first and last pieces first, and the player reads the file as its pieces arrive; skipping ahead asks DDM for that part first. The piece the player waits for comes from up to three peers at once, each from another place in it, and a video's end, where its index usually is, comes right after its first piece. A series plays from the episode you were at, and goes on with the next. The player reads from an address that works only on your own computer and only for that torrent: nothing is shared with other devices.

### Watch without saving

**Watch now** in **Add torrent** (or beside a result in [Torrent search](torrent-search.md)) plays a torrent at once in the Dannex Player: a series starts at its first episode, anything else at its main file. DDM downloads what you are about to see first, and shows on the player's bar which parts are already there. A circle turns while the film waits for the network, with what it waits for.

Nothing has to be saved. Close the player and the film waits in a temporary folder, so it goes on from the same place next time, from **Continue watching** on the [Movies](movies.md) page or from its row in the list, which says **Not saved**. It is cleared away by itself: an hour after you watched it to the end, after 14 days, or when these films together take more than 20 GB, or the drive runs short. An unfinished one then moves to **Watch later**, so you can find it again. **Movies → Settings...** changes the days and the size, or clears each film as soon as its player closes.

To keep it, press **Save** in the player (or **K**), in its progress window, or in its row's right-click menu: once the player closes it moves to your torrents folder and is an ordinary download from then on. A film you moved yourself is yours too: DDM doesn't touch it again.

## RSS feeds

Many sites publish their new torrents as an RSS or Atom feed. DDM can watch feeds, list what they hold, and add the new torrents you want by itself. Choose **Tasks → RSS feeds...**, or click the arrow next to **Add Torrent**.

![RSS feeds: the feeds DDM follows and their items](images/help/rss-feeds.webp)
*RSS feeds, and the rules that pick what to download.*

**Feeds** tab:

- Type a feed's address into **Feed address** and click **Add feed**. DDM fetches it at once, then every 30 minutes; change that under **Check feeds every ... minutes**, 5 at the least.
- Pick a feed on the left to see its articles. An article with a torrent shows a torrent icon and its size when the feed gives it. Double-click one, or select it and click **Download...**, to open **Add torrent** with it, as for any magnet link or `.torrent` address.
- **Refresh** fetches the selected feed now. **Remove** stops watching it. A feed that can't be read is shown in red, and its line at the bottom says why.

**Download rules** tab: a rule adds the torrents of new articles whose titles it matches, without asking.

- **Must contain**: words the title must contain, all of them, in any order. `|` separates alternatives (`1080p|2160p`), and `*` and `?` are wildcards. Case doesn't matter.
- **Must not contain**: words that make the rule skip an article, written the same way.
- **Regular expressions**: the two boxes hold regular expressions instead.
- **Episodes**: which episodes to take, read from `S01E05` or `1x05` in the title. `1x2` is season 1 episode 2, `1x5-8` episodes 5 to 8, `2x1-` everything from season 2 episode 1 on, and `3` all of season 3, separated by `;`. Empty: any article. A rule takes each episode once: a second release of an episode it already added is skipped.
- **Save to**: the folder its torrents go to; empty, the Torrents category's folder. **Add them without starting them** adds them as **Download Later** would.
- **Feeds**: the feeds it watches; none ticked, all of them.

Rules only look at articles that are new since the feed was last fetched, and a feed's first fetch only lists what is there. So adding a feed or a rule never downloads a whole backlog. **Matches ... articles now** shows which of the articles the feeds hold now the rule matches, to check it; download those by hand. A torrent the list already has isn't added again, and neither is one whose files are already in the folder: DDM never writes into files it didn't make without asking. The bottom line of the tab says what the rules did last, and a torrent a rule added says so in its event log.

Feeds and rules are kept in `rss.json` in DDM's data folder. DDM reads at most 5 MB of a feed.

## Torrent settings

Choose **Tasks → Torrent settings...** (or the arrow next to **Add Torrent**):

![Torrent settings: sharing, limits and what others can see](images/help/torrent-settings.webp)
*Tasks → Torrent settings...*

- **Keep sharing torrents after they finish** — off by default: a finished torrent stops, like any download. Turn it on to keep uploading to other peers after your download is complete.
  - **Stop sharing at a share ratio of** — a finished torrent stops being shared once it has sent that many times what it has (2.00: twice). Off by default.
  - **Stop sharing after sharing for … minutes** — or once it has been shared that long, over all its runs. Off by default.
  - **Stop sharing once it is shared by … others** — or once its trackers say that many others share the whole of it: it no longer needs you. Off by default; DDM asks the trackers every half hour.

  A torrent stopped by one of these says so in its event log, and isn't shared again when DDM starts. Raise or turn off the limit to share it again. A torrent can also have its own choice, in its progress window, whatever is set here for the rest.
- **Limit uploading for all torrents to** — off by default. Caps what all your torrents together send to other peers, while they download and while they share. A torrent's own upload limit, in its progress window, applies on top of it.
- **Open magnet links and .torrent files with Dannex Download Manager** — your browser's magnet links and the `.torrent` files you open then open in **Add torrent**. Off by default, and ticked when DDM opens either already (the Windows setup's choice), so unticking it gives them back. Under it, DDM says which program opens each now, for example *Now: .torrent files open with µTorrent, magnet links with Dannex Download Manager*. See [Which program opens torrents](#which-program-opens-torrents).
- **Take .torrent files from the browser, and copied magnet links** — on by default: the browser hands its `.torrent` downloads to DDM, and a copied magnet link opens **Add torrent** (with the clipboard offer on). It is `TORRENT` in **Options → File types**, so either place changes both.
- **Also ask torrent cache websites for a magnet's file list** — off by default. Torrent cache websites keep the `.torrent` files of many torrents, found by their fingerprint (the info hash). With this on, looking up a magnet link also asks them, alongside the peers, and whichever brings the file list first wins: a cached torrent's files show in about a second instead of after the peers' seconds or minutes. **Add torrent** says *Cache websites: asking...*, then *not there* when none has it, and the peers go on as before. DDM takes a cached file only when it is exactly the torrent the link names (the same fingerprint), keeps the link's own trackers, web seeds, peers and file choice, and asks over HTTPS only. Those sites see the info hash and your IP address: see [Torrents and your security](torrent-security.md#torrent-cache-websites). It applies at once, also while torrents run.

The same window has the network switches (incoming connections, the port, UPnP, uTP, the DHT, a SOCKS5 proxy) and the blocklist: see [Torrents and your security](torrent-security.md). **Use uTP too** (on by default) lets peers connect over uTP as well as TCP, on the same port: it's the protocol most torrent programs try first, and it gives way to your other traffic, so browsing stays quick while torrents run.

**More...** opens the settings fewer people need:

- **Trackers to ask when nobody shares a torrent** — one address a line. DDM asks them only for a torrent that finds no one, never for a private torrent. **Ask a public list of trackers too** adds a list kept up to date on the web; those trackers then see what you download.
- **Add the new .torrent files of this folder** — DDM watches the folder you choose and adds each `.torrent` saved in it. **Start them without asking** skips the Add torrent window. The files there are never moved or deleted.
- **Files of a torrent to leave unticked** — names with `*` for anything, separated by `;`, for example `*sample*; *.exe; *.url`. They start unticked in **Add torrent**; you can still tick them.
- **Encryption** — *Encrypt when the other side can* (the default), *Encrypted connections only*, or *No encryption*.

### Using another torrent app

To leave torrents to another program, untick **Open magnet links and .torrent files with Dannex Download Manager** and **Take .torrent files from the browser, and copied magnet links** in **Torrent settings**, and click **OK**. The browser then keeps its `.torrent` files, copied magnet links are left alone, and both open with what your system says. On Windows, where DDM still opens them after **OK** (DDM was chosen in Windows' settings, or the setup was for everyone on the PC), DDM opens **Default apps**: choose your torrent program there for `.torrent` and `MAGNET`, or use your torrent program's own option to open them. **Download with DDM** on a link still hands it to DDM, and you can still add a torrent with **Add torrent**.

### Which program opens torrents

Only one program at a time can open your `.torrent` files and magnet links. DDM never takes them from another torrent program unless you ask, and Torrent settings tells you which program has them.

- **Windows:** tick **Open magnet links and .torrent files with Dannex Download Manager** and click **OK**. DDM appears in **Open with** and in Windows' **Default apps** for both. Where nobody chose another program in Windows' settings, DDM opens them from then on. Where you chose one there (µTorrent, qBittorrent...), Windows lets no program change that choice: DDM opens **Default apps** on its own entry, where one click makes it the default. If another program takes them later, Torrent settings names it and offers **Make DDM the default** to ask again. This is for your Windows account only, and needs no administrator.
- **Linux:** the same switch makes DDM the desktop's default for both (`xdg-mime`), with the desktop entry the packages install, or one DDM writes in your home folder for the AppImage and the `.tar.gz`. Turning it off takes DDM's lines out of your `mimeapps.list`, so the desktop goes back to its own choice.
- **macOS:** the same switch makes DDM the Mac's default for both; macOS may ask you to confirm it. Without it, DDM is listed in Finder under **Open With** for a `.torrent` file, and takes one dropped on its icon in the Dock. Turning it off leaves the choice to you: another torrent app takes them when you choose it in Finder (**Get Info → Open with → Change All...**) or in that app.

When DDM starts, it only keeps its own entries pointing at the program you run (a portable copy you moved); it never takes the types back from a program you chose since. The Windows setup's **Open .torrent files and magnet links with DDM** box starts unticked when another torrent program has them, so clicking **Next** doesn't take them over; tick it to choose DDM.

DDM starts its torrent engine the first time you add a torrent. If you never use torrents, it never listens for peers.

To find peers without trackers, DDM joins the DHT through four public routers (`dht.libtorrent.org`, `dht.transmissionbt.com`, `router.bittorrent.com` and `router.utorrent.com`); any one that answers is enough. It keeps the DHT nodes it found for the next start, so later starts don't depend on those routers.

DDM's log (`logs\ddm.log` in [DDM's data folder](crash-reports.md#where-reports-are-kept)) says where it listens, for example `torrents: listening for peers on TCP port 51413 (every address, IPv4 and IPv6: [::]:51413)`. That is one socket for IPv4 and IPv6, so on Windows `netstat -ano -p tcp` (IPv4 only) doesn't list it; `netstat -ano` or `Get-NetTCPConnection -State Listen` does, under `[::]` or `::`.

On a Linux system without CA certificates (a minimal install without the `ca-certificates` package), torrents still work: peers, the DHT and `http://` trackers. An `https://` tracker can't be checked there, so DDM skips it; install that package to use those too.

With a debrid account, torrents and magnet links can go to the service instead of to peers, and DDM downloads the files from it over HTTP: see [Torrents through the service](debrid.md#torrents-through-the-service). A torrent your service already has comes from it on its own, at once, and plays while it downloads: see [Torrents the service already has](debrid.md#torrents-the-service-already-has).

## Protocols

What DDM's torrent engine (librqbit 9.1, in a fork DDM keeps) does, and what DDM adds to it:

| Protocol | In DDM |
|---|---|
| Magnet links (BEP 9) | Yes. DDM also reads a link's peers (`x.pe`), web seeds (`ws`) and selected files (`so`, BEP 53), which the engine doesn't. |
| DHT (BEP 5), over IPv4 and IPv6 | Yes, through four public routers at first, then the nodes it saved. |
| Peer exchange (BEP 11) | Yes, except for private torrents. |
| Local peer discovery (BEP 14) | Yes (Torrent settings), except for private torrents. |
| uTP (BEP 29) | Yes, besides TCP on the same port (Torrent settings). |
| Fast extension (BEP 6) | No: the engine doesn't speak it. Peers fall back to the base protocol. |
| Encryption (MSE/PE) | Yes: used with every peer that can, plain with the others. **Torrent settings → More...** makes it a must, or turns it off. |
| HTTP and UDP trackers (BEP 3, BEP 15), several tiers (BEP 12) | Yes, every tier at once. |
| Scrape (BEP 48, and UDP's) | Yes: the **Trackers** tab's numbers (DDM asks; the engine doesn't). |
| Web seeds (BEP 19) | Yes, from a `.torrent` or a magnet link (DDM serves them to the engine as a peer). BEP 17 (`httpseeds`): no. |
| Private torrents (BEP 27) | Yes: no DHT, local discovery or peer exchange for them. With several trackers, the engine asks the first only. |
| BitTorrent v2 and hybrids (BEP 52) | A hybrid works through its v1 part. A v2-only torrent is refused, saying why. |
| Padding files (BEP 47) | Yes: never shown, never written. |
| Port forwarding | UPnP (it maps the TCP port; open the UDP port yourself for incoming uTP). NAT-PMP: no. |
| IP blocklists | Yes: P2P and eMule lists, from an address, fetched again every 7 days. |
| In order, first and last pieces first | Yes (**Download in order**, **First and last pieces first**). |
| Super-seeding | No: the engine can't. |
| File priorities | Each file downloaded first, in its turn, or not at all. |
| Limits per torrent | Download and upload. |

### How DDM compares

As each program's own documentation describes it:

| | DDM | µTorrent (classic) | qBittorrent |
|---|---|---|---|
| Magnet links, DHT, PEX, local discovery, uTP | Yes | Yes | Yes |
| A magnet link's peers, web seeds and selected files | Yes | — | Yes |
| Encryption (MSE/PE) | Yes | Yes | Yes |
| Fast extension | No | Yes | Yes |
| Scrape numbers per tracker | Yes | Yes | Yes |
| Web seeds | Yes | Yes | Yes |
| BitTorrent v2-only torrents | No (hybrids yes) | No | Yes |
| UPnP / NAT-PMP | Yes / No | Yes / Yes | Yes / Yes |
| Super-seeding | No | Yes | Yes |
| File priorities | First, normal or skip | Four levels | Four levels |
| Watch while it downloads | Yes, in the Dannex Player | Paid versions | In order only, with another player |
| Seasons, samples, subtitles told apart; Quick select | Yes | No | No |
| Free space checked before it starts | Yes | Yes | Yes |
| Peers' countries and speeds | Yes | Yes | Yes |
| RSS with episode rules | Yes | Yes | Yes |
| Web downloads, videos, debrid, LAN Boost in the same program | Yes | No | No |
| Opens torrents only when you choose it, and says who does now | Yes | Asks to take them at start | An option |

## Next steps

- [Queues and the Scheduler →](queues-and-scheduler.md)
- [Video downloads →](video.md)
- [The download list →](download-list.md)
