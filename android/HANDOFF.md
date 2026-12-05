# The phone and DDM on the computer: the contract the app follows

The Android app talks to the remote control of DDM on the computer (`crates/remote`): HTTPS
under the computer's own certificate authority (pinned at pairing), `Authorization: Bearer
<token>`, no `Origin` header. This file is what the phone sends and expects, matched to the
desktop's final contract (`docs/remote-control.md`, `docs/automation-api.schema.json`). The
fake DDM in `app/src/test/java/ke/co/kavangi/dannex/remote/` (`FakeDdm.kt`,
`RemoteClientTest.kt`, `TransfersApiTest.kt`) answers in these shapes: it is the contract in
code.

Errors: a status that isn't 2xx with `{"code": "..."}` or `{"why": "..."}`. An `error` key in a
200 answer is an error too (DDM 2.1's `ErrorAnswer`). 404, 405 and 501 on a route the phone
doesn't know read as "this DDM is older": the phone says to update it, never that it failed.

## Finding the computer: mDNS `_ddm._tcp.local.`

- The SRV port is the remote control's HTTPS port.
- TXT: `ca` (SHA-256 hex of the authority), `id` (DDM's own id), `v`, `name`, `api`, `lan`,
  `node` (its iroh NodeId, 64 hex, while reach is on).
- The phone matches a paired computer by `id` (pairing's `computer`), or by `ca`; it follows
  the computer to its new address and takes `node` when it changes.

## Pairing

- The QR code and link: `https://HOST:PORT/#pair=CODE&ca=PIN&node=NODEID`.
- `GET /ca.crt` on a one-off connection, checked against the pin and the server's chain.
- `POST /api/pair {"code","name","node"}` (`node`: this phone's NodeId, when its tunnel
  started) answers `{"token","id","name","computer","node"}`: `id` is this phone's own device
  id (what `/api/forget` removes), `computer` the DDM's id (the TXT `id`), `node` DDM's NodeId.
- `POST /api/node {"node"}` (Bearer) for a phone paired before it had a NodeId: sent once, on
  the home network, after a successful list; the answer `{"node"}` is DDM's.

## Reaching the computer from anywhere (iroh)

- The phone's tunnel (`tunnel/`, Rust, iroh 1.5) dials DDM's NodeId with ALPN `ddm/remote/1`;
  the NodeId alone is enough (DDM publishes where it is reached; n0's relays when no direct path).
- One bidirectional stream per HTTP connection: the app's HTTP client connects to a local port
  on 127.0.0.1, the tunnel carries it.
- Inside: TLS with the server name **`localhost`**, trusting only the pinned authority, and
  HTTP/1.1 with **`Host: localhost`** and this phone's token (the app asks for
  `https://localhost/...` through the tunnel's port).
- A NodeId DDM doesn't know is closed with code 403, `not-paired`: the phone then pairs again or
  sends its NodeId from home.
- The home network is tried first (every 30 s while away); the Computers screen says how each
  computer is reached: home network, from anywhere (direct), from anywhere (relayed).

## Playing a computer's download: `GET /api/file/{id}`

- `Range` answered `206`; past the end `416`; a running download streams as it comes.
- `404` with `code` `gone` (moved or deleted), `not-ready` (not far enough yet) or
  `no-such-download`: the player says which (it asks with one byte when playback fails).

## Torrent search (the Search tab)

- `GET /api/search?q=&type=&min=&max=&sort=&page=` → `{"results","total","page","pages",
  "indexed","crawling"}`, 50 a page from 1. A result: `{"hash","name","size","files","kind",
  "seeds","peers","added","checked","magnet"}`; `seeds`/`peers` may be null (not checked yet);
  `added`/`checked` Unix seconds.
- `type`: `video|audio|software|document|image|archive|other`; `min`/`max` bytes; `sort`:
  `relevance|name|size|seeds|added`, a leading `-` reverses it.
- A magnet link or a hash as `q` returns that torrent alone; when the index doesn't have it the
  phone asks `POST /api/search/now {"q"}` (`{"started":"lookup","hash"}`) and polls
  `GET /api/search/{hash}` (404 `looking` while it runs, `not-found` when it gave up).
- Words with nothing found: "Look for more" sends `POST /api/search/now` (`{"started":
  "look-more","minutes":10}`), and the phone says to search again then.
- `GET /api/search/{hash}` → `{"torrent","files":[{"path","size"}],"trackers","verified"}`.
- `409 {"why":"search-off"}`: "Turn on torrent search in DDM (Search → settings)"; `400`: bad
  parameters.
- The phone shows `indexed` and `crawling`, and says that it searches what DDM collected from
  the public DHT. A result goes to the computer (`POST /api/add` with its `magnet`), to the
  phone's own torrent engine, or plays at once while it downloads on the phone.

## Files to the computer

- `POST /api/upload {"name","size","mime","sha256","folder","batch","batch_files"}` →
  `UploadStatus {"id","name","size","have","complete","saved_in","sha256"}`; posting the same
  file again finds it again. `sha256` always: read once before the file goes (while a shared
  file is copied into the app's cache, else in one pass), kept with the send. `folder`: a folder
  sent as a folder (the folder picker, or a document tree shared), the file's folder starting
  with the folder's name (`Trip/Day 1`). `batch`, `batch_files`: several files sent at once
  (picked, shared, a folder) as one batch, "3 of 12" on the computer and over them in the
  phone's outbox. The way of one send is `transfer/SendFlow.kt` (Android-free, tested against
  the fake DDM in `transfer/SendFlowTest.kt`).
- `have`: the parts the computer holds, `a-b` inclusive, comma separated. The phone sends only
  the missing parts, in order, in 4 MB pieces: `PUT /api/upload/{id}` with `Content-Range:
  bytes a-b/size`, each answered with the `UploadStatus`.
- When `complete`: "Saved on <computer> in <saved_in>" (a folder's name, never a path), in the
  list and in the notification.
- Errors: `507 {"why":"no-space","need","free"}` (the phone says how much is needed and free),
  `413 too-large`, `429 too-many-uploads` (it waits and tries again), `416 bad-range`, `400
  cut-short` / `longer-than-its-range` (it asks `GET /api/upload/{id}` and sends what is
  missing), `404 no-such-upload` (it posts the file again).
- `503 waiting-for-ok`: the person at the computer is asked first (a very large file, or one
  that would nearly fill its drive). Not an error: the row says "Waiting for <computer> to say
  yes" (one quiet notification), and the phone posts again after 5, 10, 20, 30 s, then every
  minute, or at once on `event: upload-answer` (`{name, size, ok}`, matched by name and size,
  by size alone when only one waits with it): yes, it goes next; no, as `403 refused`.
- `403 refused`: "<computer> said no. The file stays on this phone." Never tried again by
  itself (Retry asks again).
- `422 checksum-mismatch`: the computer dropped what came; the phone sends it all again from
  the start once ("Sending again: it didn't arrive whole the first time"), and a second one stops
  it with the reason. Retry then reads its checksum again and starts a new upload.
- `DELETE /api/upload/{id}` when the person cancels.

## Files and links from the computer: the outbox

- `GET /api/outbox` → `[{"id","name","kind":"file"|"link","size","mime","url"}]`.
- A file: `GET /api/outbox/{id}` with ranges, saved in the received files' folder (multi-part
  and resumable as any phone download), then `DELETE /api/outbox/{id}`.
- A link: downloaded by the phone itself, then acknowledged the same way.
- One send, one item: the list's `sent` (for the web page) has the same files under the same ids.
  The phone takes them from the outbox alone (from `sent` only for a DDM without an outbox), finds
  a file by its id from either (`DownloadDao.findFrom`), and keeps each outbox item it took
  (table `taken`) while the computer still lists it: an acknowledgement that got lost is said
  again, never taken twice (`downloads/Intake.kt`). DDM itself stops offering `sent` to a device
  once it asks for its outbox or its events.

## A post shared to the computer: what it found

- `POST /api/share` of a social site's post with a `quality` → `{"pending":true,"post":true,
  "look"}` from DDM 2.3 on (no `look` before: the share sheet says only that it was sent).
- The phone follows `look` (`remote/PostLooks.kt`): `GET /api/share/{look}` after 1.5 s, then
  every 1.5 s for a minute and every 5 s after, for 10 minutes at most; `event: post` ends it at
  once while events are heard. `PostLook`: `state` `looking` | `found` (`items`, `photos`,
  `videos`, `started`, `title`) | `nothing` | `failed`, with `reason` `sign-in`, `removed`,
  `empty`, `refused`, `timeout`, `no-helper` or `error` (an unknown one reads as `error`; never
  `why`, which marks error answers). `404 no-such-look`: DDM was closed meanwhile (the phone says
  "stopped"); `404` without it, or `401`: let go, nothing said.
- The share sheet shows it as it goes (`ui/share/PostResult.kt`) and closes once found; nothing
  or failed stays, with Try again (the same computer and quality) and Open post. An end while no
  sheet shows it is a notification (`Notices.postLooked`) with the same two buttons; its Try again
  sends again in the background (`ActionsReceiver.POST_RETRY`, the share in the intent).

## Events: `GET /api/events` (Server-Sent Events)

- `outbox` (at once, then on each change), `list` (at most once a second), `upload` (an upload
  became complete), `upload-answer` (the person answered about a file: `{name, size, ok}`),
  `post` (a post's look-up ended: a `PostLook`), `ping` (every 15 s).
- While the app is in front the phone listens and reconnects after a drop; without events it
  asks for the list and the outbox every 15 s (every 30 s in the background, and every 15
  minutes with the app closed, for files sent to it).
