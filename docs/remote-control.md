# Control DDM from your phone

Add a download from your phone, or from another computer at home, and watch it run on the
computer where DDM is: paste a link or a magnet link, send a `.torrent` file, see the list with
its progress, and pause, start or remove downloads. Your phone opens a small page that DDM
itself serves; nothing is installed on the phone, and no outside service is involved.

On Android, [DDM for Android](phone-app.md) does more: it downloads on the phone too, and reaches
your computer from anywhere, not only at home (see [From anywhere](#from-anywhere)). It pairs the
same way, with the QR code below.

The remote control is **off until you turn it on**, it answers **only phones and computers you
paired** with a code DDM shows, and it listens **only on your local network** (your Wi-Fi or your
cable), never on an address the internet can reach.

![Options, Remote](images/options-remote.webp)

## Turn it on

1. **Options → Remote**.
2. Tick **Let phones and computers on the local network control DDM**.
3. Click **OK**.

The page then says **On** and shows the address to open, such as `https://192.168.1.20:8463/`.

The first time, Windows may ask whether to let DDM communicate on networks: allow it on private
networks, or the phone can't reach DDM.

## Pair your phone

1. On the computer: **Options → Remote → Pair a device...** It shows a QR code, the address and an
   8-digit code.
2. On the phone, on the same Wi-Fi: scan the QR code with the camera (or type the address). The
   QR code also carries the fingerprint of DDM's own certificate authority, which DDM's phone app
   checks, so the app trusts your DDM without a warning; the browser ignores it.
3. The browser warns that the connection's certificate isn't trusted. That is expected: DDM made
   its own certificate, on your computer, and no public authority knows it. To be sure the page is
   your DDM's, open the warning's details: the certificate's **SHA-256 fingerprint** is the one
   **Options → Remote** shows. Then continue to the page (**Advanced → Proceed** in Chrome,
   **Show details → visit this website** in Safari).
4. The code is filled in when you scanned the QR code; otherwise type it. Give the phone a name,
   and tap **Pair**. The window on the computer says so, and closes with **Done**.

A code works once, for ten minutes, and not after five wrong tries: click **New code** for
another. To keep the page one tap away, add it to the phone's home screen (the browser's menu:
**Add to Home screen**).

![The page on a phone](images/remote-phone.webp)

## What the page does

- **Add**: a download's address or a magnet link, or a `.torrent` file from the phone. Pick a
  **Category** (or let the file's type pick it), and **When**: **Start now**, or wait in a queue.
  A torrent is added with all its files, once DDM has read them (a magnet link can take a moment).
  If it isn't added after all (nobody shares it, or its files are on the computer already), the
  phone says why.
- **The list**: every download with its progress, speed and size, with **All**, **Unfinished**
  and **Finished**. **Pause** and **Start** each one; **×** removes it from the list, and with
  **Delete the file too**, deletes its file from the computer.
- **The queues**: start and stop each one.
- **Paste**: what you copied in another app, added at once.
- **Sent to this phone**: files sent from the computer (right-click a download → **Send to** →
  **Phone**), each with **Save**. A save cut off by the network goes on where it stopped.
- The bar at the top shows the total speed and the free space where your downloads go.

A video's page (YouTube, Vimeo, TikTok…) asks which quality: **Best quality**, **1080p**,
**720p**, **480p**, **Audio (MP3)**, **Audio (original)**, or **Choose on the computer** (DDM's
Download video window opens there). Tick **Always use this for videos** to stop being asked.

## Files between your phone and the computer

DDM's phone app sends files to the computer (one, several at once, or a folder as a folder), and
the computer sends files, folders and links to the phone. On the computer, every moment of it is
named, so nothing ever looks stuck.

**A file coming from the phone** opens its own window, like a download's progress window (above
your other windows, without taking the keyboard), and the tray says "Pixel is sending you a
file". The window follows it:

- **Waiting for Pixel to start**: the phone announced it; its first bytes haven't come yet.
- **Receiving from Pixel**: how far (a bar and a percentage), how fast, how long is left, and how
  it comes: **over the local network** (the same Wi-Fi or cable, straight to the computer: the
  fastest, so a phone at home is best sent from there), **directly over the internet**, or
  **through a relay** (from anywhere, below).
- **No bytes from Pixel for 40 sec**: and why that is likely: on the same network, the phone's
  screen is off or DDM asleep on it, or it left the Wi-Fi or went out of range; from anywhere, it
  lost its connection or changed network (Wi-Fi to mobile data). What to do: open DDM on the phone
  and keep it open until the file is in. Nothing needs doing on the computer: it goes on by itself
  when the phone is back, and nothing is lost (what came is kept for a week, even across a
  restart).
- **Checking...**: every byte came; DDM checks it (its SHA-256, against the phone's own when the
  phone gives it: a file that came damaged is dropped, the window says so, and the phone sends it
  again).
- **Saved in Video**: with **Open**, **Show in folder** and **Change folder...**. The file is in
  the list as a finished download "From Pixel", and the tray says so.

**Hide** keeps it coming without its window (it opens again once the file is saved); **Cancel**
stops it and deletes what came. Files sent together share one window: "3 of 12 files".

**Phones**, in the Categories tree, shows all of it in the list's place: your paired phones, each
**here** (DDM is open on it) or **away since** when; what is coming from them; what you sent them;
and **What the phones sent**, every file each phone sent, with **Open**, **Show in folder**, **Send
back** and **Forget**.

**Where files from phones go**: **Options → Remote → Files and reach**: the download folder sorted
into category folders (the default), **a folder per phone** (the download folder, in a folder of
each phone's name), one folder, or asked each time; and each phone may have its own folder. A
folder sent as a folder keeps its folders there. **Ask before a file over 4 GB or one that nearly
fills the drive** (on by default): DDM asks "Pixel wants to send you movie.mkv (9 GB)" with **Take
it** or **Refuse** (in the Phones view too), and the phone waits for the answer. A file that can't
fit at all is refused at once, with how much room it needs.

**Sending to the phone**: right-click a download → **Send to** → the phone's name (a torrent's or a
gallery's folder goes as a folder), or **Phones → Send files...** / **Send a folder...**. When the
phone can't take it now, DDM says so first: "Pixel is away since 14:02. It gets the file when it's
back: DDM keeps it for a week", with **Send anyway** or **Cancel**; while the remote control is
off, **Turn on and send**. Each file sent says how it is going: **Waiting for Pixel**, **Sending,
45%**, **Delivered** (every byte went), **Saved on the phone** (the phone said so), with **Cancel**
(that phone no longer gets it) and **Send again**.

## Share from other apps

Send a link from any app on the phone (YouTube, the browser, WhatsApp) straight to DDM: **⋮ →
Share from other apps** shows the steps for your phone.

- **Android**: [DDM for Android](https://dannex.kavangi.co.ke/android.html) is in the share menu
  as soon as it's installed (**Share → Download with DDM**). Without it, the page itself installs
  as an app and appears in the share menu (**Share → Dannex**). Chrome
  installs only a page it trusts, so the first time, let the phone trust your DDM: **Get DDM's
  certificate**, then **Settings → Security → Encryption & credentials → Install a certificate →
  CA certificate**, and choose the file. Open the page again and tap **Install**.
- **iPhone and iPad**: Safari has no share menu entry for web pages, so a shortcut stands in.
  Trust your DDM once (**Get DDM's certificate**, then **Settings → Profile Downloaded →
  Install**, then **General → About → Certificate Trust Settings**). In **Shortcuts**, make a
  shortcut with **Open URLs** set to the address the page shows followed by **Shortcut Input**,
  turn on **Show in Share Sheet** and name it Dannex. Or simply copy a link and tap **Paste** on
  the page.

The certificate is DDM's own, made on your computer the first time the remote control starts. It
can vouch only for addresses on your home network (and your computer's name), never for a web
site, and the key that made it was thrown away at once.

A link shared while the phone is away from home waits on the phone, and goes to DDM as soon as
the phone is on the same network as the computer again (or on your VPN to it, see below).

Downloads added from the phone are like the ones you add on the computer: they go into the
category's folder, follow the queues, the Scheduler and the speed limits, and go through the
network adapter you chose in **Options → Proxy / Socks** (and stop when it disconnects). The
page shows the language your phone uses when DDM has it, and follows its light or dark mode.

## Torrent search from the phone

A paired phone searches the torrents your DDM found on the DHT ([Torrent search](torrent-search.md)),
the same results as the computer's **Search** view, and adds one with its magnet link as any
other. While torrent search is off on the computer, the phone is told so.

For app developers, the routes (each with the paired device's `Authorization: Bearer` token;
the answers' shapes are `SearchAnswer`, `SearchDetails` and `SearchNowAnswer` in
[automation-api.schema.json](automation-api.schema.json)):

| Route | What it answers |
|---|---|
| `GET /api/search?q=&type=&min=&max=&sort=&page=&n=` | The results, 50 a page from page 1: each torrent's `hash`, `name`, `size`, `files`, `kind`, `seeds` and `peers` (null when not known), `added` and `checked` (Unix seconds), `magnet`; with `total`, `pages`, `indexed` (the index's torrents) and `crawling`. `q` as typed in the Search view (`"a phrase"`, `-word`; a magnet link or a hash asks for that torrent alone). `type`: `video`, `audio`, `software`, `document`, `image`, `archive`, `other`. `min`, `max`: bytes. `sort`: `relevance` (the default), `name`, `size`, `seeds`, `added`, each in its natural order; `-size` turns it around. `n` (optional): your number for this search, higher for each newer one: a device's searches are answered one at a time, the newest first, and one that a newer search replaced before DDM searched for it is answered `503` with `superseded` (without `n`, in the order they arrive). |
| `GET /api/search/{hash}` | One torrent by its info hash (40 hex digits): `torrent` (as above), its `files` (`path`, `size`; the first 1,000), `trackers` (none for a torrent found on the DHT: its peers come from the DHT) and `verified`. 404 `not-found` when the index hasn't it, `looking` while DDM asks the DHT for it. |
| `POST /api/search/now` with `{"q": "…"}` | Asks the DHT now: a magnet link or hash is looked up (`{"started": "lookup", "hash": …}`; then `GET /api/search/{hash}` answers once it is found), words make DDM look at more of the DHT for ten minutes (`{"started": "look-more", "minutes": 10}`; search again to see what came). |

While torrent search is off in DDM, each answers `409` with `{"why": "search-off"}`; a bad
question answers `400`; a search DDM couldn't answer within five seconds answers `503`
`no-answer` (ask again). To add a result, send its `magnet` to `POST /api/add` (or hand it to the
phone's own torrent engine).

## Your paired devices

**Options → Remote** lists the paired devices, when each was paired and when it was last seen.
Select one and click **Remove**: it is refused from its next request on, at once (no need for
**OK**). On the phone, the page's **⋮ → Forget this device** does the same from that side.

Lost your phone? Remove it in Options. To stop everyone at once, untick the box: nothing listens
any more.

## Where it listens

- **Listen on**: **Every local network address** (the default) listens on each private address of
  the computer (`192.168.x.x`, `10.x.x.x`, `172.16–31.x.x`, IPv6's `fd…`, and a cable straight to
  another computer's `169.254.x.x`), one by one, and
  follows them when you join another network. **This computer only** listens on `127.0.0.1`. Or
  pick one address of one adapter.
- **Port**: `8463` unless another program uses it; then pick another (1024 to 65535).

There is no need to open a port on your router: away from home, your paired phone reaches DDM
by itself (below). A VPN to your home network works too (WireGuard, Tailscale): with Tailscale,
choose its address in **Listen on**.

## From anywhere

Once paired, DDM's phone app reaches your computer on any network: mobile data, another Wi-Fi,
behind your provider's shared address (CGNAT), with nothing to set up. Leave the computer at home
and add, watch and get downloads from wherever you are; it reconnects by itself.

**Options → Remote → Files and reach... → Reach this computer from anywhere** (on by default).
The phone and DDM connect directly whenever they can (a hole punched through both routers);
when they can't, the traffic goes through a relay. The relays only pass encrypted data along:
they can't read it, and DDM's own certificate is still checked inside it, end to end. The relays
are those of iroh, the open-source library DDM connects with, unless you set your own in
**Files and reach... → Relay server** (a relay's `https://` address, iroh-relay); it applies when
you click OK, and DDM's log names the relay in use. Only devices you paired are let in: any other
is refused before anything is said. DDM's log says, for each connection, whether it went directly
or through a relay, and its round trip. While a **Network adapter** is chosen in
[Options → Proxy / Socks](options.md#proxy--socks), reach from anywhere stays off (it can't be held to
one adapter); your phone still reaches DDM on the local network.

Phones paired before this version: pair them again, or let their app send its key once over
the home network (`POST /api/node`), to reach DDM from anywhere.

## Found by its name

While it listens on your local network, DDM says so there the way printers and speakers do
(mDNS / DNS-SD, as a `_ddm._tcp` service), on each address it listens on. DDM's phone app finds
your computer by it, at its address of the moment: when the computer gets another address (a new
router, Wi-Fi instead of the cable), the app follows it without pairing again. Your other DDMs
find it the same way (LAN Boost). Nothing is said while the remote control is off, or listens on
this computer only, and DDM says goodbye when it stops. DDM speaks it itself: Windows needs no
Bonjour, and it shares the port with whatever else uses it.

What it says: the computer's name, DDM's version, the port, an id of this DDM and the fingerprint
of its certificate authority (the one the pairing QR code carries), by which a paired phone or DDM
recognises it. Nothing about your downloads.

## For programs: the page's API

(Programs made for aria2, such as AriaNg, speak aria2's own requests to DDM instead: see
[Programs made for aria2](aria2.md).)

DDM's own page and its phone app use the same requests, over HTTPS, each with the token the
device got when it paired (`Authorization: Bearer …`):

| Request | What it does |
|---|---|
| `POST /api/pair` `{"code", "name"}` | Pairs: `{"token", "id", "name", "computer"}` (`id` the device's own, `computer` this DDM's, as its mDNS records' `id`) |
| `GET /api/list` | Every download with its progress, the queues, the categories, the free space |
| `POST /api/add`, `POST /api/torrent` | Adds an address or a magnet link, or a `.torrent` file's bytes: `{"id"}`, or `{"pending": true, "torrent"}` while DDM reads a torrent |
| `POST /api/act`, `POST /api/queue` | Pauses, starts, removes downloads; starts and stops queues |
| `GET /api/file/{id}` | A download's file (`id` as `/api/list` gives it), to play or save |
| `POST /api/share` `{"title","text","url","quality","category","start"}` | What another app shared: DDM finds the link in it and adds it (`{"id"}`); a video's page or a post without `quality` answers `{"video": true}`; a post DDM looks up by itself answers `{"pending": true, "post": true, "look"}` |
| `GET /api/share/{look}` | What DDM found in that post, or what came of a torrent: a `PostLook` |
| `POST /api/node` `{"node"}` | The device's iroh NodeId, for reach from anywhere: answered as `GET /api/reach` |
| `GET /api/reach` | Where DDM is found now: `{"node","relay","addrs","home"}` (below) |
| `POST /api/upload` `{"name","size","mime","folder","batch","batch_files","sha256"}` | Sends the computer a file: an `UploadStatus` (the last four optional) |
| `PUT /api/upload/{id}` | A piece of it (`Content-Range: bytes a-b/size`), any order |
| `GET /api/upload/{id}`, `DELETE` | What came (`have`); cancels |
| `GET /api/outbox` | What the computer sent this device: `[OutboxItem]` |
| `GET /api/outbox/{id}`, `DELETE` | A file sent (ranges); the device has it (received) |
| `GET /api/events` | What happens, as Server-Sent Events |
| `POST /api/forget` | Unpairs the device |

The JSON shapes are in [automation-api.schema.json](automation-api.schema.json) (`UploadStart`,
`UploadStatus`, `NoSpace`, `OutboxItem`, `UploadAnswer`, `FileAnswer`, `PostLook`).

**Posts shared from the phone.** A social site's post (a Facebook or Instagram post, a post on
X...) shared with a `quality` is looked up on the computer with no window, and its photos and
videos are added (`ask` opens Download a post on the computer instead, with no `look`). The answer comes at once with the look-up's `look` id; `GET /api/share/{look}`
then answers a `PostLook`: `state` is `looking`, then `found` (`items` added, of which `photos`
and `videos`; `started`: now, else they wait in the main queue; `title`: the post's name as its
files are named), `nothing` (read, but nothing to save) or `failed` (it couldn't be read), with a
`reason` for the last two: `sign-in` (only people signed in see it: choose a browser signed in to
the site in **Options → Sites Logins → Cookies for video sites**), `removed`, `empty`, `refused`
(the site turned DDM away for now), `timeout`, `no-helper` (DDM is still getting the programs that
read posts) or `error`. A reason a program doesn't know reads as `error`. Only the device that
shared the post sees its look-up, kept an hour; `404 no-such-look` means DDM doesn't know it (it
was closed before it finished: nothing was added). `event: post` says the same `PostLook` once it
ended. A DDM before 2.3 answers no `look`: the post was sent, and that is all it says.

**Torrents from the phone.** DDM reads a torrent before it adds it, which can take a magnet link
some minutes. `POST /api/add`, `/api/torrent` and `/api/share` answer its id as `torrent` (2.5),
and `GET /api/share/{torrent}` and `event: post` say what came of it, as for a post: `found` once
it is in the list (`title` its name, `started`), else the `reason`: `timeout` (nobody who shares it
answered), `exists` (its files are in its folder already, and DDM writes over none of them) or
`error` (it couldn't be read).

**Files to the computer.** `POST /api/upload` with the file's name (a name only: no folder is
ever taken from the phone) and size answers an `UploadStatus` (`id`, `have`: the parts it holds,
`start-end` inclusive, comma separated; `via`: how the request came, `local`, `direct` or
`relay`). Optional: `folder`, the folder it is in when a folder is sent as a folder, relative and
starting with its name (`Trip/Day 1`; each part is cleaned as a name is, `..` and drives are
dropped), kept so on the computer; `batch` and `batch_files`, the phone's own id for files sent
together and how many they are ("3 of 12 files"); `sha256`, the file's SHA-256 in hex, checked
once it is whole. Send the rest in `PUT /api/upload/{id}` pieces with
`Content-Range: bytes a-b/size`, in any order, each written to the disk as it comes; after a
drop, `GET /api/upload/{id}` (or the same `POST` again) says what came, and only the rest is sent.
The last piece answers `complete: true`, `saved_in` (the name of the folder it is in on the
computer, never a path: "Saved on WORK-PC in Downloads") and `sha256` (the file's, as the
computer read it, for the phone to compare); the file is then in the list on the
computer, as a finished download "From <phone>", and DDM says so (Open, Show in folder, Change
folder...). It goes where Options → Remote →
Files and reach says: the download folder sorted into category folders (the default), one
folder, or asked each time (it waits in the download folder until then), or that device's own
folder; a folder that can't take it never stops a transfer (the file goes to the download folder,
and DDM says so). Errors: `507 {"why":"no-space","need","free"}` (not enough room: free some, or
choose another folder on the computer), `503 waiting-for-ok` with `Retry-After` (a very large file,
or one that would nearly fill the drive: the person at the computer is asked, and the answer
waited for 8 s; post again later, or at once on `event: upload-answer`), `403 refused` (they said
no; for half an hour), `422 checksum-mismatch` (the file came whole but isn't the one whose
`sha256` was given: what came is dropped, `have` is empty, send it all again), `413 too-large`
(over 1 TiB), `429 too-many-uploads`
(16 unfinished from one device), `416 bad-range` (a piece outside the file), `400 cut-short` /
`longer-than-its-range` (the piece's bytes didn't match its range: what fit is kept), `404
no-such-upload`. An unfinished upload is kept a week.

**Files and links to the phone.** Right-click a download → Send to → Phone (every paired phone) or a phone by its name, or Tasks → Send to phone...:
the item waits in the device's outbox until the device says it has it. `GET /api/outbox` lists
`{id, name, kind: "file"|"link", size, mime, url, folder}` (`folder`: a file of a folder sent as a
folder, the folder it is in, starting with its name: `Photos/2024`); a file is `GET
/api/outbox/{id}` (ranges, so a
phone that lost the network goes on where it was); a link is downloaded by the phone itself.
`DELETE /api/outbox/{id}` acknowledges it: DDM shows it saved on the phone (once every byte went,
before that, it shows it delivered). Items are kept a week; a phone that is away gets them when it
comes back, and DDM can send one again, or take it back (it leaves that phone's outbox). The page's
list (`GET /api/list`'s `sent`) offers the same files under the same ids, for a browser to save; a
device that asks for its outbox or its events (the phone app) is no longer offered them there, so
it takes each file once.

**Events.** `GET /api/events` stays open while the app runs (`text/event-stream`): `event:
outbox` with the device's whole outbox (at once, and when it changes), `event: list` with the
list as `GET /api/list` gives it (when it changed, at most once a second), `event: upload` with
an `UploadStatus` that became complete, `event: upload-answer` with an `UploadAnswer` (`{name,
size, ok}`: the person answered whether to take a file), `event: post` with a `PostLook` that
ended (a post the device shared or a torrent it sent, above), and `event: ping` every 15 s. Nothing
needs polling. While it is open the phone counts as here (Send to phone sends at once); once it
closes, DDM says the phone is away since then.

### Reach from anywhere: the contract

- **Transport**: [iroh](https://github.com/n0-computer/iroh) 1.x (QUIC, hole punching, relays).
  DDM's node key is made once (`remote/reach/node.key` in its data folder); its NodeId is the
  lowercase hex of its public key (64 digits).
- **Where the phone learns it**: the pairing link and QR code (`#pair=CODE&ca=SHA256&node=NODEID`),
  `POST /api/pair`'s answer (`node`), `POST /api/node`'s answer, and DDM's mDNS TXT records
  (`node=`). The NodeId alone is enough to dial while iroh's DNS address lookup (number 0's)
  holds DDM's relay, which DDM publishes there; that publishing can fail for hours on a lossy
  network, so a paired device asks DDM itself as well:
- **Where DDM is found now** (`GET /api/reach`, and `POST /api/node`'s answer): `node` (null
  while reach is off), `relay` (its relay's `https://` address, or null), `addrs` (iroh's direct
  addresses, `ip:port`: the local network's and the public ones it found) and `home` (the remote
  control's own addresses on the local network, `ip:port`). The phone keeps them and dials the
  whole address (straight to the computer from the first packet when a direct path is there,
  the relay at once otherwise, no lookup), and at home tries `home` when the address it kept
  doesn't answer. Paired devices only: none of it is published.
- **The phone's own NodeId**: sent when pairing (`POST /api/pair` `{"code","name","node"}`) or
  later, over the home network or from anywhere once known (`POST /api/node` `{"node"}`, with
  the device's token). Only NodeIds of paired devices are let in: any other connection is closed
  right after the QUIC handshake (error code 403, reason `not-paired`), before any stream.
- **Protocol**: ALPN `ddm/remote/1`. Each bi-directional stream is one connection to the remote
  control's HTTPS: open a stream, do TLS inside it with server name `localhost`, trusting only
  DDM's authority (the `ca` pin), and speak HTTP/1.1 (`Host: localhost`) with the device's
  `Authorization: Bearer` token, as on the home network. One stream per HTTP connection; several
  at once are fine. Every route above works over it, ranges and events too, and the torrent search's (`/api/search`)
  as every route of the page's API does: a route added there is reached from anywhere with the
  same check. A request over it must carry the token of the device whose NodeId connected. LAN Boost's routes don't answer
  over it.
- **Paths**: direct when the two can reach each other, else through the relay; iroh moves the
  connection to a direct path when one opens. DDM logs which, and the round trip.

`GET /api/file/{id}` gives a finished download's file, or a download still running as far as it
has come: the rest is sent as it arrives, so a phone plays a video while DDM downloads it. It
takes one range (`Range: bytes=…`, answered `206` with `Content-Range`), so a player seeks; its
`Content-Type` follows the file's name. Only the files of downloads in the list are given, by
their id, never a path, and the answer says nothing of where the file is. `404` with `code`
`gone` (the file was moved or deleted), `not-ready` (not downloaded far enough to read: paused,
or a torrent or video still under way) or `no-such-download`; `401` `not-paired` without a
paired device's token.

## Security

What keeps the remote control safe, in short:

- **Off by default**, and nothing listens while it is off.
- **Paired devices only**: every request but pairing needs the token the device got when it
  paired. A pairing code works once, for ten minutes, with five tries, and tries are slowed down.
  The settings keep a fingerprint of each token, not the token.
- **Your local network only**: DDM listens on the computer's private addresses (and a cable's,
  which only the computer at its other end reaches), one by one, never
  on every address at once.
- **Encrypted**: HTTPS, with a certificate made on your computer and kept; its fingerprint is in
  Options, to compare with the one the phone's browser shows. Installed on a phone, DDM's
  certificate authority vouches only for local network addresses and names (its name
  constraints), and its own key no longer exists.
- **Files sent to a phone**: each has an address of its own with a random key, given only to
  paired devices, for that file, for a day.
- **Web pages can't use it**: requests must name DDM's own address, come from its own page, and
  carry the token; DDM's page can't be shown inside another site.
- **Only downloads**: a paired device lists, adds, pauses, starts and removes downloads, and
  starts and stops queues, searches the torrent index, saves the files sent to it and plays the
  downloads' own files. It can't change settings (torrent search is turned on only on the
  computer), open windows on the computer, or see folders (the list it gets has no paths, and a
  file is asked for by its download's id only).

Found a problem? Please report it privately, as [SECURITY.md](../SECURITY.md) says.
