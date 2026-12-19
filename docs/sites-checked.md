# Sites checked

The public music and video pages DDM's browser extension is tried on, what each one serves, and
what DDM caught there. Each page is opened in a new browser profile that holds only DDM's
extension, its media played, DDM's button clicked, and one choice downloaded.

Only free, public pages are on the list: no page that needs signing in, and no copy-protected
service (Spotify, Netflix, Apple Music, Deezer, Tidal and others that use DRM). On those the
button says **Protected** and sends nothing: DDM never takes DRM apart.

Last checked on 19 December 2026, in Chrome without a window (headless), on the version that becomes 2.5.0.

Every kind of web player is also checked on DDM's own test server, in Chrome, Brave and Firefox:
see [Players checked](players-checked.md).

## What each kind of page serves

| Kind | What the player loads | What DDM does |
|---|---|---|
| A file (MP4, WebM, MP3, Ogg) | One address | Downloads it, in pieces at once |
| HLS stream | A playlist (`.m3u8`) and its pieces | Reads the playlist itself, offers its qualities, downloads the pieces at once and joins them (no video helper needed) |
| HLS stream locked with a key (AES-128) | The same, plus a key that unlocks the pieces | The extension asks for the key as the page does and hands it to DDM with your choice, so a key server that answers only the page (its sign-in, its robot check) doesn't stop the download |
| DASH stream | A manifest (`.mpd`), video and sound apart | Downloads both and joins them |
| Video site's own page (YouTube and the like) | Streams the site's player asks for | Asks DDM's video helper, which knows the site |
| Copy-protected (DRM) | Encrypted media and a licence | Says **Protected**, sends nothing |

## Results

| Page | Kind | Result |
|---|---|---|
| [YouTube](https://www.youtube.com/watch?v=aqz-KE-bpKQ) | Video site (DDM's video helper) | Caught: eight qualities up to 2160p, shown 0.13 s after the click; 144p saved (14 MB) |
| [hls.js demo, AES-128 stream](https://hlsjs.video-dev.org/demo/) | HLS locked with a key | Caught: six qualities offered with their sizes, the key handed over by the page, the 128p choice saved (4.8 MB) |
| [Video.js demo](https://legacy.videojs.org/advanced/) | A file | Caught: MP4 offered and saved (22 MB) |
| [W3Schools video](https://www.w3schools.com/html/html5_video.asp) | A file | Caught and saved (770 KB) |
| [W3Schools audio](https://www.w3schools.com/html/html5_audio.asp) | A sound file | Caught and saved (14 KB), with MP3, Opus and FLAC offered beside the original |
| [Internet Archive audio](https://archive.org/details/MLKDream) | A sound file | Caught and saved under its own name ("I Have a Dream") |
| [DW live TV](https://www.dw.com/en/live-tv/channel-english) | Live HLS | Caught: five qualities offered, and its sound recorded while it was on. A recording with the picture stopped by itself after a few seconds, when two requests in a row got no answer: being fixed |
| [FIP](https://www.radiofrance.fr/fip) | Live radio | Caught: the station's name and eight choices offered; the recording not tried |
| [Radio Paradise](https://radioparadise.com/player) | Live radio | Caught: the choices shown 0.05 s after the click, the sound saved (29 MB). The station sends about half an hour of songs as one file; DDM names it after the song playing |
| [SomaFM](https://somafm.com/player/#/now-playing/groovesalad) | Live radio (endless stream) | Not reached: its stream servers refused this connection, so nothing played |
| [NPR podcast](https://www.npr.org/podcasts/510289/planet-money) | Podcast, a sound file | Not reached: a question about cookies covers the page, with no way to refuse, and the test accepts nothing |
| [Boomplay](https://www.boomplay.com/) | Music, stream locked with a key | Not reached: the site's robot check stops a browser without a window. In a person's browser the page passes it, and the extension then hands the song's key over with the choice |
| [Mixcloud](https://www.mixcloud.com/discover/) | Music, stream | Not reached: robot check, as Boomplay's |
| [Vimeo](https://vimeo.com/76979871) | Video site | Not reached: robot check ("Verify to continue") |
| [Bandcamp](https://bandcamp.com/discover) | Music, a file | Not reached: robot check |
| [SoundCloud](https://soundcloud.com/forss/flickermood) | Music, HLS | Not reached: the page stayed empty in a browser without a window |
| [Audiomack](https://audiomack.com/trending-now) | Music, stream | Not reached: the trending page listed no song in time |
| [Dailymotion](https://www.dailymotion.com/embed/video/xc0a1mm) | Video site | Not reached: its server refused the page ("Forbidden") |
| [NHK World live](https://www3.nhk.or.jp/nhkworld/en/live/) | Live HLS | Not reached: the page didn't finish loading in time |
| [JW Player demos](https://web.archive.org/web/2023/https://demos.jwplayer.com/) | HLS | Not reached: the page didn't finish loading in time |

"Not reached" means the test never got as far as playing the media, for the reason given; it says
nothing against DDM on that site. Those pages are checked again by hand, in a person's browser.

## Run it yourself

The check is the `sites` case of the extension's test in real browsers:

```
E2E_SITES=hlsjs-aes,videojs,w3s-video node tools/extension/e2e.mjs chrome --only=sites
```

`E2E_SITES=all` tries every page on the list (`tools/extension/e2e/sites.mjs`); each result is
written to `target/e2e/sites.jsonl` as it comes.
