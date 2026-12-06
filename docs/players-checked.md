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
lab's video is 16 seconds long).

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
| many | Two players on one page (TS and fMP4); the second one is clicked |
| swap | The page changes its player's stream after it starts |

## Results

RESULTS

## What was fixed

- The browser's own HLS player (Chrome's and Safari's) plays `<video src=playlist>`. When the
  playlist's address has no extension and its server calls it a plain file, the extension took
  the player's address for a file: the menu offered it as **TS**, and DDM downloaded a few KB of
  text with its file engine. The extension now reads the start of a player's own address when
  asked; a playlist becomes the tab's stream, with its texts and its key handed to DDM.
- An address that answers with a video stream's playlist where a file was expected (Add URL, the
  clipboard, the browser) is downloaded by DDM as a video, in its best quality, instead of saving
  the playlist as the file.
