# Dannex Download Manager for Android

DDM on the phone: a download manager of its own (several connections per file, resume after a
kill or a restart, Wi-Fi only, named queues with their hours, folders per kind of file, torrents
with streaming, a player) and the remote for the DDMs on your computers (their lists, adding to
them, sending files both ways, torrent search through them), at home and from anywhere.

Kotlin, Jetpack Compose (One UI's look: large titles, rounded cards, a floating tab bar, the
side panel), Media3, OkHttp, Room, WorkManager, libtorrent4j, and a small Rust library for iroh.
GPL-3.0-or-later, as the rest of DDM. Nothing leaves the phone but the downloads themselves, the
pages and searches you open in its browser, the requests to your own computers, the browser's block
lists (fetched from easylist.to every few days; which pages you open is not sent), and (when allowed
in Settings) one look a day at the releases pages on GitHub of DDM and, once videos were saved, of
what reads their pages: no analytics, no Google services, no proprietary SDK.

## Build

Tools (the versions this was built and tested with):

| | |
|---|---|
| JDK | 21 |
| Android SDK | platform 37, build-tools 36, NDK 28.2.13676358 |
| Gradle / AGP / Kotlin | 9.6.0 (wrapper) / 9.4.1 / 2.4.21 |
| Rust | stable, targets `aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android` |
| cargo-ndk | 4.1.2 (`cargo install cargo-ndk --version 4.1.2 --locked`) |

```sh
./gradlew assembleDebug                # build/outputs/apk/debug: ke.co.kavangi.dannex.debug, beside a release
./gradlew testDebugUnitTest            # unit, fake-DDM and Robolectric tests (Android 7 to 16)
./gradlew lintDebug                    # a call newer than Android 6 without its guard fails the build
./gradlew connectedDebugAndroidTest    # on a phone: share sheet, pinned TLS, a download, the player
                                       # (it uninstalls the app after; on a phone someone uses, install
                                       # app-debug-androidTest.apk and run `am instrument -w
                                       # ke.co.kavangi.dannex.debug.test/androidx.test.runner.AndroidJUnitRunner`)
./gradlew assembleRelease              # R8, one APK per processor and the universal one
./gradlew assembleBench                # the release build as ke.co.kavangi.dannex.bench, to measure frame times
```

`assemble*` builds `tunnel/` (iroh) for the four processors first; `-PddmTunnel=false` leaves it
out (the app then reaches computers on the home network only, and says so).
`-PddmAbiSplits=false` builds the universal APK alone. `-PddmVideoTools=false` leaves out what reads
video pages (below): a quicker build whose videos go to a paired computer, and the app says so.

The iroh tunnel's own tests: `cd tunnel && cargo test` (two endpoints on one computer, a TCP
connection through, a megabyte both ways).

## Releases

One universal APK (arm64-v8a, armeabi-v7a, x86_64, x86; native libraries 16 KB aligned for
Android 15's 16 KB-page phones), published as `dannex-android.apk` on each GitHub release, so
this address always gives the newest:

    https://github.com/Riskraptor/dannexdownloadmanager/releases/latest/download/dannex-android.apk

The app looks there once a day (Settings → About, "Look for updates") and offers the new one: the
APK for the phone's own processor (`dannex-android-arm64-v8a.apk` and so on) when the release has it,
else the universal one.

Sizes of 2.5's release build: the universal APK about 86 MB; one per processor about 32 MB
(armeabi-v7a) to 34.5 MB (arm64-v8a). Most of it is native: libtorrent (13 to 16 MB a processor)
and the iroh tunnel (5.5 to 10.5 MB), compressed in the APK and unpacked at install for the
phone's own processor only. The video tools the phone looks pages up and saves videos with add
12.4 to 13.5 MB to each processor's APK (5.6 MB of it the same for all, kept once) and 35.5 MB
to the universal one.

Screens, taken on a Galaxy S23 Ultra (Android 17, One UI 9): on the website's
[Android page](https://dannex.kavangi.co.ke/android.html).

### The signing key (the owner's, made once, kept off the repository)

Android installs an update only when it is signed with the same key as the installed app, so
this key is made once and kept safe for good (a backup somewhere other than the release machine):

```sh
keytool -genkeypair -v -keystore dannex-release.jks -alias dannex -keyalg RSA -keysize 4096 -validity 36500 \
  -dname "CN=Riskraptor, O=Dannex Download Manager"
```

On the machine that builds releases, before `./gradlew assembleRelease`:

| Variable | |
|---|---|
| `DDM_ANDROID_KEYSTORE` | the `.jks` file's path |
| `DDM_ANDROID_KEYSTORE_PASSWORD` | its password |
| `DDM_ANDROID_KEY_ALIAS` | `dannex` (the default) |
| `DDM_ANDROID_KEY_PASSWORD` | the key's password, when it differs from the store's |

In GitHub Actions: the `.jks` base64-encoded in a secret, written to a file at the start of the
job, and the passwords as secrets. Without the variables the release APK is left unsigned
(`-PddmDebugSigned=true` signs a test build with this computer's debug key).

## Which Androids

`minSdk 23` (Android 6.0) to `targetSdk 36` (Android 16), compiled against 37. 23 is the floor
of the AndroidX libraries the app is made of: core 1.19, activity 1.13, lifecycle 2.11, Compose
UI 1.12, Room 2.8, WorkManager 2.11, DataStore 1.2, CameraX 1.6 and Media3 1.11 all declare
`minSdkVersion 23` (Navigation Compose 2.10 asks for 24, so the app has its own small navigator
instead). Every newer call is guarded by its version (lint's `NewApi` stops the build), and the
Robolectric tests run on Android 7, 8, 9, 10, 12, 13, 14, 15 and 16 (Robolectric has no Android 6;
lint covers it):

| What differs | How |
|---|---|
| The Download folder | Android 6 to 10: storage asked once, at the first download (else DDM's own folder); 11 and later: no permission |
| Notifications | 13 and later: asked once, at the first download; Settings shows when Android has them off |
| Notification channels | 8 and later |
| Picture in picture | 8 and later |
| Following the network | 7 and later: the default network; 6: every network, the active one read again |
| Open by default (torrents) | 12 and later: its own page; older: the app's page |
| Themed icon | 13 and later (monochrome layer); 8 and later adaptive; older a picture |
| Quick Settings tile | 7 and later |
| Videos on the phone | 7 and later (what reads their pages is built for it); 6: a paired computer's DDM does it, and the sheet says so. Streams found in a page work on 6 too |
| Foreground service types | 10 and later (dataSync, mediaPlayback) |
| Starting that service from the background | 12 and later: refused, unless the person let DDM run without battery limits (or in the seconds after an update, and after a restart up to 14). The transfers then run as an ordinary job, some minutes at a time, and a quiet notification says that opening DDM lifts it |
| The service's time | 15 and later: six hours in a day, given back when the app is opened; then the ordinary job |
| Why the app was stopped | 11 and later: Android's own account of it; older: a mark written while transfers run |

### Phones that stop apps

Makers' battery savers stop apps beyond what Android does. `core/LastStop.kt` notices it (a mark
kept while transfers run, and Android's account of the app's last end), the Downloads tab says so once,
and `core/Makers.kt` has the steps for the phone in hand with the settings screens they are on. The
makers document none of these screens but Samsung, so each is tried only when the phone has it, and
DDM's page in the phone's settings stands in for it. `adb shell am force-stop` during a download,
then opening the app a few minutes later, shows the card.

### Videos on the phone

`video/` looks a page up and saves what is chosen; `ui/video/` is the sheet. From outside, the app
uses `VideoSheet(page, media)`, `Graph.video` (`VideoDesk`) and, for a row that has `media`, the one
hook in `Downloads.start` (`OwnTransfers`).

- **What reads the pages** goes into the APK at build time (`packVideoTools` in
  `app/build.gradle.kts`): a Python for each processor, a small JavaScript engine and the page
  reader, each pinned by version and SHA-256. Android 10 and later run only programs installed with
  the app, so they go in as `lib*.so` and run from the app's library folder. The page reader and the
  engine's files that are the same for all four go in once, as assets. All of it is unpacked once per
  version, on first use, off the main thread (`Tools`).
- **The page reader renews itself** (`ToolUpdates`): looked for after it was used, once a day, and
  after an hour when it couldn't make a page out, with Settings' "Look for updates" only. The
  release's sums must be signed with the key in `res/raw/reader_release_key.asc`, the file must have
  its sum and start on this phone; else the one the app came with stays.
- **Cookies** go to the page reader only when the person says so, as a file for that one look
  (`CookieFiles`), gone when it ends; one left by a look Android ended in the middle goes at the next
  start. They go to a stream only on the page's own site, never from a secure address to an open one
  (`Address.sameSite`).
- **Files** come through the app's own `Transfer`; **streams** (HLS, DASH, clear-key AES-128) through
  `Fetch`, several pieces at once, kept one by one so a stop loses nothing. Media3's extractors and
  muxers put them together (`Demux`, `Join`) without converting anything. They hold H.264, H.265,
  AV1, VP9, AAC, Opus and Vorbis; a choice that can't be joined says so before it is taken.
- **Protected streams** (Widevine, PlayReady, FairPlay, SAMPLE-AES) are named as protected. Nothing is
  ever tried with them.

To raise a version: change it and its SHA-256 in `app/build.gradle.kts` (the page reader's from its
signed `SHA2-256SUMS`), then build: the task refuses a file that isn't the one pinned.

## Code

```
app/src/main/java/ke/co/kavangi/dannex/
  core/        formats, network, the schedule, Android's settings pages, widget, tile, updates
  queues/      named queues: their timetable, what holds and wakes them, their alarm
  naming/      file names and types, titles, links: ports of the desktop's naming
  data/        Room (downloads, torrents, computers, uploads, playback), settings (DataStore)
  downloads/   the phone's engine: segments, transfers, storage, notifications, the service
  torrent/     libtorrent4j: add, choose files, seed, stream while downloading
  video/       videos on the phone: pages looked at, streams, what is fetched, joined, recorded
  player/      Media3: the player screen, gestures, subtitles, episodes, PiP, background
  remote/      pairing, the pinned authority, the API, discovery, the iroh tunnel, search, transfers
  share/       the share sheet's entry
  transfer/    files to the computers (resumable)
  ui/          One UI's parts, each tab and screen, the side panel and navigation
tunnel/        Rust: the iroh tunnel (JNI), its tests and a test peer (examples/testpeer.rs)
tools/         make_icon.py: the launcher icon and the notification icon from the Comet's geometry
```

What the desktop DDM needs for the parts it doesn't have yet: [HANDOFF.md](HANDOFF.md).
