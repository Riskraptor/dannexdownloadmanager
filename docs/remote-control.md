# Control DDM from your phone

Add a download from your phone, or from another computer at home, and watch it run on the
computer where DDM is: paste a link or a magnet link, send a `.torrent` file, see the list with
its progress, and pause, start or remove downloads. Your phone opens a small page that DDM
itself serves; nothing is installed on the phone, and no outside service is involved.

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

## Share from other apps

Send a link from any app on the phone (YouTube, the browser, WhatsApp) straight to DDM: **⋮ →
Share from other apps** shows the steps for your phone.

- **Android**: DDM installs as an app and appears in the share menu (**Share → Dannex**). Chrome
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
| `GET /api/search?q=&type=&min=&max=&sort=&page=` | The results, 50 a page from page 1: each torrent's `hash`, `name`, `size`, `files`, `kind`, `seeds` and `peers` (null when not known), `added` and `checked` (Unix seconds), `magnet`; with `total`, `pages`, `indexed` (the index's torrents) and `crawling`. `q` as typed in the Search view (`"a phrase"`, `-word`; a magnet link or a hash asks for that torrent alone). `type`: `video`, `audio`, `software`, `document`, `image`, `archive`, `other`. `min`, `max`: bytes. `sort`: `relevance` (the default), `name`, `size`, `seeds`, `added`, each in its natural order; `-size` turns it around. |
| `GET /api/search/{hash}` | One torrent by its info hash (40 hex digits): `torrent` (as above), its `files` (`path`, `size`; the first 1,000), `trackers` (none for a torrent found on the DHT: its peers come from the DHT) and `verified`. 404 `not-found` when the index hasn't it, `looking` while DDM asks the DHT for it. |
| `POST /api/search/now` with `{"q": "…"}` | Asks the DHT now: a magnet link or hash is looked up (`{"started": "lookup", "hash": …}`; then `GET /api/search/{hash}` answers once it is found), words make DDM look at more of the DHT for ten minutes (`{"started": "look-more", "minutes": 10}`; search again to see what came). |

While torrent search is off in DDM, each answers `409` with `{"why": "search-off"}`; a bad
question answers `400`. To add a result, send its `magnet` to `POST /api/add` (or hand it to the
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

Don't make DDM reachable from the internet (a router's port forwarding): the remote control is
made for your home network. To reach it while away, use a VPN to your home network instead
(WireGuard, Tailscale): with Tailscale, choose its address in **Listen on**.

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
  starts and stops queues, searches the torrent index, and saves the files sent to it. It can't
  change settings (torrent search is turned on only on the computer), open
  windows on the computer, or see folders (the list it gets has no paths).

Found a problem? Please report it privately, as [SECURITY.md](../SECURITY.md) says.
