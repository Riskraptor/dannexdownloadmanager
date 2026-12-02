# What the phone app needs from DDM on the computer

The Android app (this folder) talks to the remote control DDM already has (`crates/remote`):
HTTPS under the computer's own certificate authority, `Authorization: Bearer <token>`, no
`Origin` header. It is written against the endpoints below; each one the computer doesn't have
yet is met with a fallback the app explains, so it works with DDM 2.1 today and gains each
part as the desktop ships it. The fake server in
`app/src/test/java/ke/co/kavangi/dannex/remote/FakeDdm.kt` and `TransfersApiTest.kt` answers
every one of them in the shapes below: they are the contract.

Errors: a status that isn't 2xx with `{"code": "..."}` or `{"why": "..."}`. The app also takes
an `error` key in a 200 answer as an error (DDM 2.1's `ErrorAnswer`). Unknown endpoints (404,
405, 501) read as "this DDM is older", never as a failure of the phone's.

## Corrections to the first version of this file

- `POST /api/pair` answers `id`: that is **this phone's** device id on the computer (what
  `/api/forget` takes), not the computer's. A computer is known by its authority's SHA-256.
- A computer's name comes from its authority's common name, `Dannex Download Manager (NAME)`.
- mDNS `id=` isn't needed: computers are matched by `ca` alone.

## 1. Finding the computer again: mDNS `_ddm._tcp`

- Service `_ddm._tcp.`, the remote control's port.
- TXT `ca=<64 lowercase hex: SHA-256 of the authority's DER>` (the phone's match) and
  `node=<iroh EndpointId>` (section 2), when the computer has one.
- Why: a new DHCP address, Wi-Fi to cable: the phone finds the computer at its new address
  without pairing again. Fallback: the last address; then "from anywhere" (section 2); then
  "Can't reach <PC>" with Try again and Pair again.

## 2. From anywhere: iroh

The phone reaches its computers away from home through iroh (QUIC, hole punching, n0's
relays when no direct path is found), with the HTTPS inside unchanged: the authority pin and
the token hold end to end. The phone's side is `android/tunnel` (Rust, iroh 1.5).

- The computer runs an iroh endpoint, its secret key kept in its data folder so its
  `EndpointId` stays the same, with ALPN **`ddm/remote/1`**.
- Each bidirectional stream is one TCP connection to the remote control's HTTPS port: copy
  bytes both ways until either side closes (`finish()` the send side when the TCP side ends).
- Its id is given to the phone as `&node=<EndpointId>` in the pairing link and QR code
  (`https://HOST:PORT/#pair=CODE&ca=SHA256&node=ID`) and as `node=` in the mDNS TXT record.
- **Host check**: through the tunnel the phone still asks for the computer's last home address
  (its certificate names it, so TLS verifies as at home), so `Host:` is that address. A
  connection that came in over iroh must be let through the remote control's Host guard (it is
  already authenticated by the token inside TLS); mark such connections when handing them to
  the HTTPS server, or accept any `Host` from 127.0.0.1 forwarded by the iroh side.
- Optional hardening: only accept iroh connections from phones paired with this computer (the
  phone can send its own `EndpointId` at pairing as `node` in `POST /api/pair`; it does not yet).
- The phone shows how it reaches each computer: home network, from anywhere (direct), from
  anywhere (relayed).

## 3. Playing a computer's file on the phone: `GET /api/file/{id}`

- `{id}`: a download's id from `/api/list`. `Range: bytes=a-b` honoured (`206`,
  `Content-Range`, `Accept-Ranges: bytes`), `Content-Type` and `Content-Length` sent.
- `404` when the file is gone. Fallback: "Send to phone" (`/get/{id}/{key}/{name}`).

## 4. Torrent search (the Search tab)

- `GET /api/search?q=&type=&min=&max=&sort=&page=` → `{"results":[hit…], "page", "pages", "total"}`.
  A hit: `{"infohash", "name", "size", "seeders", "leechers", "added", "type", "magnet",
  "files" (a count), "source"}`. `type` is `video|audio|software|book|other` or empty (all);
  `min`/`max` bytes; `sort` `seeders|size|added|name`.
- `GET /api/search/{infohash}` → the hit with `"files":[{"path","size"}]`, `"trackers":[…]`,
  `"description"`.
- `POST /api/search/now {"q"}`: search the sources now (the index answers sooner next time).
- `409 {"why":"search-off"}` while search is turned off in DDM: the phone says
  "Turn on torrent search in DDM" (Options).
- From a result the phone adds the magnet to the computer (`/api/share`), to its own torrent
  engine, or plays it at once while it downloads on the phone.

## 5. Files both ways

Phone to computer, resumable:

- `POST /api/upload {"name","size","mime"}` → `{"id"}`.
- `PUT /api/upload/{id}` with `Content-Range: bytes a-b/total`, pieces of 4 MB, in order →
  `{"have": n}`; with the last piece, where the file was saved: `{"have": n, "saved": "C:\\…\\name"}`
  (the phone shows "Saved on PC in C:\\…").
- `GET /api/upload/{id}` → `{"have": n}`: where to take up again after a network change or
  the app being closed. `DELETE /api/upload/{id}` cancels (the part file is removed).
- `507 {"why":"no-space"}` when the computer's disk is full.
- The file's name is the phone's; the computer makes it unique and puts it in its category's
  folder (as a download of that type).

Computer to phone, the outbox:

- `GET /api/outbox` → `{"items":[{"id","name","size","mime","kind":"file"|"link","url"?}]}`.
- `GET /api/outbox/{id}` the file's bytes (Range honoured); a `link` is downloaded by the
  phone itself from `url`.
- `DELETE /api/outbox/{id}`: saved (or dismissed); the computer stops offering it.
- DDM 2.1's `sent` list in `/api/list` keeps working beside it.

## 6. Events: `GET /api/events`

Server-sent events (`text/event-stream`): `event: outbox`, `list`, `progress`, `ping` (every
30 s). The phone reconnects after a drop (2 to 60 s) and, without it, asks every 15 s.
