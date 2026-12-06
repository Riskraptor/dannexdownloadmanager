# Players checked

Every kind of web player DDM's browser extension has to catch, built on DDM's own test server
(the lab's players lab, `/players/`), never on a real site. Each page is served from one address
and its video from another, as on a real site, and many guard their video the way sites do: the
pieces answer only the page's player (its page as the Referer, its origin, a browser's
User-Agent), the key only with the page's cookie, the addresses have no extension, or expire.

For each page, in each browser, a new browser profile that holds only DDM's extension opens it,
lets its player play, points at the video, clicks DDM's button, picks the first row of its menu
and presses **Start Download** in DDM. The table says whether the button showed, what the menu
listed, whether it showed the video's length, whether the download completed, whether the file
is named after the page's title and of the right type, and how long the file plays (probed; the
lab's video is 16 seconds long, the other video of a page with two 12).

A stream of one MPEG-TS video with no qualities to choose from is listed twice: as the **TS** it
is and as an **MP4** (the same pieces put in an MP4 once downloaded, nothing encoded again). Both
rows are downloaded and probed. On a page that loaded two streams (two players, or one player that
swapped its stream), the menu also offers **Download all 2 videos**: it is clicked, and both
downloads must complete with no window opening, named after the page's title (numbered as DDM
numbers a name already taken, "(1)"), each as long as its video.

This is an automated test: `node tools/extension/e2e.mjs chrome brave firefox --only=players`
(`E2E_PLAYERS=hls,owner` for some pages only). It fails on any page that gives other than the lab
says it should (`/players/list.json`).

## The pages

| Page | What its player does |
|---|---|
| progressive | Plays an MP4 file from the other address |
| hls | An HLS stream played by the page's own script (as hls.js does), the pieces fetched with the page's origin |
| owner | The case behind this page: an HLS stream locked with a key (AES-128), at addresses with no extension (`/aes/0/<hex>`), the key only with the page's cookie, a browser's User-Agent and the page's origin needed, at most 4 pieces at once, each a little late |
| native | The browser's own HLS player (`<video src=playlist>`; the page's script where the browser has none), at an address with no extension, served as a plain file |
| live | A live HLS stream (no end): listed, not downloaded |
| cmaf | HLS of fMP4 pieces, played through Media Source |
| dash | A DASH manifest of the same pieces, played through Media Source |
| once | Each playlist answers only once (the player's own request), then refuses |
| token | The pieces' addresses signed, refused 90 seconds after the playlist gave them |
| frame | The player in a frame of the same site |
| xframe | The player in a frame of another site |
| shadow | The player inside a page part's shadow DOM |
| worker | The stream fetched through the page's service worker |
| small | A 2×2 player and a hidden one: no button over a player nobody sees |
| many | Two players on one page (TS, 16 s, and fMP4, 12 s); the second one is clicked |
| swap | The page changes its player's stream after it starts (TS, 16 s, then fMP4, 12 s) |

## Results

Run on 2026-12-06 in Chrome 158, Brave (Chromium 158) and Firefox 161, headless, each in a new
profile (Edge wasn't installed on the computer that ran them). Every page gives what the lab
says it should, in all three: 16 of 16.

The live page's stream is listed but not downloaded (it has no end), so its row has no length
to show. Nobody can see the small page's players, so no button shows over them. In the
**Download all** column every file is numbered, "(1)" and on: the page's own row was downloaded
under its title just before, the three browsers save to one folder, and DDM numbers a name
already taken.

### Chrome

| Page | Button | Listed | Length shown | Download | Named after the title | Plays (s) | MP4 row | Download all |
|---|---|---|---|---|---|---|---|---|
| progressive | yes | MP4 file, 16 sec | yes | complete | yes | 16.0 | - | - |
| hls | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| owner | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| native | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| live | yes | MP4 file, quality 180p | no | n/a | - | - | - | - |
| cmaf | yes | MP4 file, 16 sec | yes | complete | yes | 16.1 | - | - |
| dash | yes | MP4 file, 16 sec | yes | complete | yes | 16.1 | - | - |
| once | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| token | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| frame | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| xframe | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| shadow | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| worker | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| small | no | - | no | n/a | - | - | - | - |
| many | yes | MP4 file, 12 sec | yes | complete | yes | 12.1 | - | 2 of 2 complete (Harbor Lights two players - Players Lab (1).ts, 16.0 s; Harbor Lights two players - Players Lab (2).mp4, 12.1 s) |
| swap | yes | MP4 file, 12 sec | yes | complete | yes | 12.1 | - | 2 of 2 complete (Harbor Lights swapped - Players Lab (1).ts, 16.0 s; Harbor Lights swapped - Players Lab (2).mp4, 12.1 s) |

### Brave

| Page | Button | Listed | Length shown | Download | Named after the title | Plays (s) | MP4 row | Download all |
|---|---|---|---|---|---|---|---|---|
| progressive | yes | MP4 file, 16 sec | yes | complete | yes | 16.0 | - | - |
| hls | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| owner | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| native | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| live | yes | MP4 file, quality 180p | no | n/a | - | - | - | - |
| cmaf | yes | MP4 file, 16 sec | yes | complete | yes | 16.1 | - | - |
| dash | yes | MP4 file, 16 sec | yes | complete | yes | 16.1 | - | - |
| once | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| token | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| frame | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| xframe | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| shadow | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| worker | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| small | no | - | no | n/a | - | - | - | - |
| many | yes | MP4 file, 12 sec | yes | complete | yes | 12.1 | - | 2 of 2 complete (Harbor Lights two players - Players Lab (4).ts, 16.0 s; Harbor Lights two players - Players Lab (5).mp4, 12.1 s) |
| swap | yes | MP4 file, 12 sec | yes | complete | yes | 12.1 | - | 2 of 2 complete (Harbor Lights swapped - Players Lab (4).ts, 16.0 s; Harbor Lights swapped - Players Lab (5).mp4, 12.1 s) |

### Firefox

| Page | Button | Listed | Length shown | Download | Named after the title | Plays (s) | MP4 row | Download all |
|---|---|---|---|---|---|---|---|---|
| progressive | yes | MP4 file, 16 sec | yes | complete | yes | 16.0 | - | - |
| hls | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| owner | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| native | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| live | yes | MP4 file, quality 180p | no | n/a | - | - | - | - |
| cmaf | yes | MP4 file, 16 sec | yes | complete | yes | 16.1 | - | - |
| dash | yes | MP4 file, 16 sec | yes | complete | yes | 16.1 | - | - |
| once | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| token | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| frame | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| xframe | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| shadow | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| worker | yes | TS file, 16 sec; MP4 file, 16 sec | yes | complete | yes | 16.0 | complete, 16.1 s | - |
| small | no | - | no | n/a | - | - | - | - |
| many | yes | MP4 file, 12 sec | yes | complete | yes | 12.1 | - | 2 of 2 complete (Harbor Lights two players - Players Lab (7).ts, 16.0 s; Harbor Lights two players - Players Lab (8).mp4, 12.1 s) |
| swap | yes | MP4 file, 12 sec | yes | complete | yes | 12.1 | - | 2 of 2 complete (Harbor Lights swapped - Players Lab (7).ts, 16.0 s; Harbor Lights swapped - Players Lab (8).mp4, 12.1 s) |

### Before

What the pages did before the fixes below. Each was measured in Chrome as it was fixed; Brave
and Firefox were first run with every fix in.

| Page | Before |
|---|---|
| native (Chrome, Brave: the browser's own player) | The menu offered the player's address as a **TS file**, and DDM downloaded a few KB of the playlist's text with its file engine, which never finished (the case this lab was built for) |
| hls, owner, native | No length in the menu, and each quality's playlist counted as a video of its own: the lab's server, as many CDNs do, lets any site read the playlists, and refuses a read that carries cookies |
| every TS page | One row, **TS**: no MP4 row |
| cmaf, dash | **MP4 file, quality 180p**, with no length |
| many, swap | The page's first stream downloaded (the 16-second TS) instead of the clicked player's 12-second fMP4; no **Download all** |
| xframe, in Firefox | No button found: the test's pointer never reached a frame of another site, which Firefox runs in another process (a limit of the test's driver, not of the button: the system's mouse does reach it). The test now points in that frame itself |

## What was fixed

- The browser's own HLS player (Chrome's and Safari's) plays `<video src=playlist>`. When the
  playlist's address has no extension and its server calls it a plain file, the extension took
  the player's address for a file: the menu offered it as **TS**, and DDM downloaded a few KB of
  text with its file engine. The extension now reads the start of a player's own address when
  asked; a playlist becomes the tab's stream, with its texts and its key handed to DDM.
- An address that answers with a video stream's playlist where a file was expected (Add URL, the
  clipboard, the browser) is downloaded by DDM as a video, in its best quality, instead of saving
  the playlist as the file.
- A stream with no qualities to choose from, its pieces MPEG-TS, was one row. It is now two, TS
  and MP4, each with the video's length; the MP4 is made of the downloaded pieces with nothing
  encoded again (kept as the TS when that can't be done). A stream of one fMP4 quality is the MP4
  row it is, with its length, rather than "quality 180p".
- A page with several players offered only the video under the button. Its menu now offers
  **Download all N videos**: each of the page's streams is looked up and downloaded as a video,
  with its playlists, cookies, Referer and key, without opening a window for each.
- The extension reads a stream's playlists in the player's page, with the page's cookies. A
  server that lets any site read them (`Access-Control-Allow-Origin: *`, as the lab's and many
  CDNs answer) refuses a read with cookies, so the extension had nothing: no length in the menu,
  and every quality's playlist counted as a video of its own. It now reads them without the
  cookies when refused, as most players do.
- A player that plays from the page's script (a MediaSource) has no address of its own; the
  extension finds its stream by the video's length. A master playlist and its quality's playlist
  are as long, so on a page of two videos the first stream was taken; the master is taken now.
  A player that hasn't said its length yet shows the playlist's in the menu, and its stream is not
  guessed ahead (the click would have shared the guess).
- A length that couldn't be read was kept as none for good; it is read again at the next ask.
