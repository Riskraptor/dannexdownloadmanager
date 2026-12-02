# Third-party assets

| Asset | Author | Licence | Where |
|---|---|---|---|
| Lucide icons v1.63.0 (toolbar, dialog glyphs) | Lucide Icons and Contributors | ISC — `crates/app/assets/icons/lucide/LICENSE` | `crates/app/assets/icons/lucide/` |
| Tango Icon Theme 0.8.90, 25 of its icons (the icon before a file's or folder's name where the system has none of its own, and until the system's is ready: every window that names a file; this computer and the local network where a download's server is) | The Tango Desktop Project (Ulisse Perusin, Steven Garrity, Lapo Calamandrei, Ryan Collier, Rodney Dawes, Andreas Nilsson, Tuomas Kuosmanen, Garrett LeSage, Jakub Steiner), <http://tango.freedesktop.org> | Public domain — crates/app/assets/icons/tango/README.txt | crates/app/assets/icons/tango/ |
| flag-icons 7.6.0 (language flags: picker, View → Language, README) | Panayiotis Lipiridis and contributors, <https://github.com/lipis/flag-icons> | MIT — `crates/app/assets/flags/LICENSE` | `crates/app/assets/flags/` |
| flag-icons 7.6.0, all 250 country flags in one picture (where a download's server is: Download File Info, the progress window, Properties), drawn by `crates/geo/examples/flag_atlas.rs` | Panayiotis Lipiridis and contributors, <https://github.com/lipis/flag-icons> | MIT — `crates/geo/data/LICENSE-flag-icons` | `crates/geo/data/flags.png` |
| DB-IP IP to Country Lite, a monthly edition (which country a download's server is in, looked up on the computer, never sent anywhere), packed by `tools/geo/build.py` | DB-IP, <https://db-ip.com>: IP Geolocation by DB-IP | Creative Commons Attribution 4.0 International, <https://creativecommons.org/licenses/by/4.0/>; the edition used is in `crates/geo/data/SOURCE.txt` | `crates/geo/data/ipcountry.bin.xz` |
| Patrick Hand (the README's hand-drawn pictures, as outlines; not in the app) | Patrick Wagesreiter | SIL Open Font License 1.1 — `tools/readme/node_modules/@fontsource/patrick-hand/LICENSE` | `docs/images/races-*.svg` |
| *Big Buck Bunny* (the film in the README's pictures of the download button over a video; not in the app) | Blender Foundation, <https://peach.blender.org> | Creative Commons Attribution 3.0 | `docs/images/video-button-*.webp`, `docs/images/help/video-button.webp` |
| Silk icon set 1.3 (Categories tree) | Mark James, <http://www.famfamfam.com/lab/icons/silk/> | Creative Commons Attribution 2.5 — `crates/app/assets/icons/silk/readme.txt` | `crates/app/assets/icons/silk/` |
| Fluent UI System Icons 1.1.345, 49 of its icons (the Metro theme's toolbar, categories, file types and title-bar buttons), recoloured white to be tinted | Microsoft Corporation, <https://github.com/microsoft/fluentui-system-icons> (commit 9eb184e) | MIT — `crates/app/assets/themes/metro/icons/LICENSE` | `crates/app/assets/themes/metro/icons/` (its magnet, Torrents, torrent-file and Hide to the notification area icons are DDM's own) |
| adwaita-icon-theme 51.0, 50 of its icons (the Adwaita theme's toolbar, categories, file types and title-bar buttons), unchanged; its one-colour icons are drawn in the theme's text colour when read | The GNOME Project, <https://gitlab.gnome.org/GNOME/adwaita-icon-theme> (commit 70ecd52) | LGPL-3.0 (of LGPL-3.0 or CC BY-SA 3.0 US) — `crates/app/assets/themes/adwaita/icons/LICENSE`, `COPYING` | `crates/app/assets/themes/adwaita/icons/` (its PDF, torrent-file and Hide to the notification area icons are DDM's own) |
| breeze-icons 6.31, 51 of its icons (the Breeze theme's toolbar, categories, file types and title-bar buttons), unchanged; its one-colour icons are drawn in the theme's text colour when read | Uri Herrera and the KDE Visual Design Group, <https://invent.kde.org/frameworks/breeze-icons> (commit 60ca517) | LGPL-3.0-or-later — `crates/app/assets/themes/breeze/icons/LICENSE` | `crates/app/assets/themes/breeze/icons/` (its PDF and Hide to the notification area icons are DDM's own) |

The app icon, "Comet" (`art/Dannex Download Manager.png`: a white-hot head falling towards the
lower right of a night-sky rounded square, its tail three ember streaks converging into it), is
original to Dannex Download Manager. It is drawn from geometry as SVG by
`tools/icon/comet_logo.py` (its sources in `tools/icon/comet/`), and every size the app, its
installers and their wizard panels, the browser extension, the website and the README use is
drawn by `tools/icon/build_icon.py`; the README's four block icons, in the same style, by
`tools/readme/icons.py`. Comet replaced Dannex's first icon (a white D whose counter was a
download arrow, on an indigo-to-teal rounded square), which itself replaced the icon of the
project DDM grew from, Mister Download Manager, whose globe with a hat
and moustache was made by that project's author, Ahmed Nefzaoui, with ChatGPT (OpenAI's image
generation).

The Luna, Aero and Aqua themes' icons (`crates/app/assets/themes/luna/icons/`, `aero/icons/`,
`aqua/icons/`) were drawn for Dannex Download Manager, as were the Metro, Adwaita and Breeze
icons named DDM's own above; each set's `SOURCES.txt` lists them.

The README's block icons (`docs/images/icons/`: arrow, globe, gift, magnet) were made for it
with OpenAI's GPT-5 Image Mini by `tools/readme/icons.py`, given the original project's app icon
(the globe above) as the style to follow.

## Archive extraction

The libraries Link grabber's archive extraction is built on (all compatible with DDM's GPL-3.0):

| Library | Licence | For |
|---|---|---|
| [zip](https://crates.io/crates/zip) 9.1 | MIT | .zip, with [deflate64](https://crates.io/crates/deflate64) (MIT) and WinZip AES ([RustCrypto](https://github.com/RustCrypto) aes, hmac, pbkdf2: MIT OR Apache-2.0) |
| [lzma-rust2](https://crates.io/crates/lzma-rust2) 0.23 | Apache-2.0 | .xz |
| [tar](https://crates.io/crates/tar) 0.4 | MIT OR Apache-2.0 | .tar |

7z and RAR archives are extracted by [7-Zip](https://www.7-zip.org/) (GNU LGPL, with the
unRAR restriction for its RAR code), run as a separate program when the user has it installed.
It is neither bundled nor linked: UnRAR's licence doesn't allow its code in a GPL program, and a
built-in 7z decoder made DDM about 1 MB larger.

## Torrent search

The index of torrent search (`crates/search`) is [SQLite](https://sqlite.org/)'s full-text search
(FTS5), built into the program: SQLite is in the public domain, and the Rust libraries that build
and call it, [rusqlite](https://crates.io/crates/rusqlite) and
[libsqlite3-sys](https://crates.io/crates/libsqlite3-sys), are MIT. The DHT client, the metadata
exchange and the ranking are DDM's own. The Search node's magnifying glass
(`crates/app/assets/icons/app/search.svg`) was drawn for DDM.

## Dannex Player

The Dannex Player (Play, Watch now) is [mpv](https://mpv.io/), by the mpv, MPlayer and mplayer2
projects (GNU GPL 2.0 or later; its builds also LGPL 2.1 or later parts, FFmpeg's among them),
run as a separate program with DDM's own settings. It is neither bundled nor linked: on Windows
and macOS DDM downloads the official build from
[mpv's own releases](https://github.com/mpv-player/mpv/releases) when the player is first wanted,
checked against the SHA-256 GitHub publishes for that file, and keeps it up to date; on Linux it
uses the system's mpv package. Its source is at <https://github.com/mpv-player/mpv>.

System resources used at run time and **not** bundled: Windows fonts (Segoe UI, Tahoma,
Arial) and each system's own file-type icons (the Windows shell's, macOS Finder's, the Linux
desktop's icon theme).

DDM contains no artwork, text or code from Internet Download Manager (see the README).
