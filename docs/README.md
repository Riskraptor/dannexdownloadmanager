# Dannex Download Manager — documentation

Dannex Download Manager (DDM) is a free download manager for Windows and Linux (and, still experimental, macOS). It is laid out the way Internet Download Manager users expect: a toolbar, categories on the left, one list of downloads and a browser extension that hands downloads to it.

These pages explain each part of the program. The tutorials walk through the things people do most, one task each.

![The main window](images/main-light.webp)

## Start here

- **[Getting started](getting-started.md)** — install DDM (setup, portable or zip on Windows; the packages on Linux; the .dmg on a Mac), choose a language and find your way around the main window.
- **[Your first download](guide-first-download.md)** — a two-minute walk-through from copied link to opened file.

## Downloading

- **[Adding downloads](adding-downloads.md)** — Add URL, the clipboard, the drop target, batch downloads and lists of links, and Start Download versus Download Later.
- **[Link grabber and archives](link-grabber.md)** — many links at once, from a page, a folder or all the browser's open tabs, in one list with their real names and sizes; zip, 7z and rar archives extracted when they are downloaded.
- **[Site grabber](site-grabber.md)** — explore a web site a few links deep and download its pictures, documents or media, or the whole site to read offline.
- **[Browser integration](browser-integration.md)** — the extension for Chrome, Edge, Brave, Opera, Vivaldi and Helium (from the Chrome Web Store) and Firefox (it comes with DDM), which downloads it takes, and what happens when DDM isn't running.
- **[Run DDM on a server](server.md)** — DDM without a window on a home server or NAS (Docker, Unraid), downloading into its folders; send it downloads from your phone or browser.
- **[DDM for Android](phone-app.md)** — downloads on the phone itself: its browser, videos and playlists, queues, and keeping downloads going.
- **[Control DDM from your phone](remote-control.md)** — add links, magnets and torrents from a phone or another computer, and watch and control the list; with DDM for Android, from anywhere, with files both ways.
- **[Downloads on your Android phone](phone-downloads.md)** — what keeps a phone's downloads running with the screen off (Tecno, Infinix, Xiaomi, Samsung and others need one or two switches), changing between Wi-Fi and mobile data, memory cards and large files.
- **[Queues on your Android phone](phone-queues.md)** — downloads that start at night, on weekdays, on Wi-Fi or while the phone charges; and what the phone's Downloads page does: search, sort, a file's own page, checksums, many links at once.
- **[Videos on your Android phone](phone-videos.md)** — share a video page with DDM and save it on the phone itself: qualities up to what the site has, only the sound, subtitles, a part, whole playlists, live broadcasts.
- **[The browser on your Android phone](phone-browser.md)** — DDM for Android's own browser: save the videos, sounds, files and pictures a page holds, ads and trackers stopped, private tabs, bookmarks, and DDM as the phone's browser.
- **[Programs made for aria2](aria2.md)** — AriaNg and aria2's browser add-ons send their downloads to DDM and show its list, over aria2's JSON-RPC.

## Organising

- **[The download list](download-list.md)** — columns, filters, the categories tree, selecting many downloads, finding one, and deleting downloads with or without their files.
- **[Queues and the Scheduler](queues-and-scheduler.md)** — run downloads a few at a time, start and stop them by the clock, and turn the computer off when they are done.

## Speed and connections

- **[Connections and speed](connections-and-speed.md)** — the progress window, how DDM splits a file over several connections, resuming, the Speed Limiter, and one download over several internet connections at once (Wi-Fi, a cable, a phone).
- **[LAN Boost](lan-boost.md)** — your computers at home give each other the files they have or are downloading, at the local network's speed.

## Video and torrents

- **[Video downloads](video.md)** — download a video from its page (YouTube, Vimeo and many more).
- **[Sites checked](sites-checked.md)** — the public music and video sites DDM is tested on, what each one serves, and what DDM catches there.
- **[Image galleries](galleries.md)** — download a gallery's pictures (Wikimedia Commons, Flickr, DeviantArt and many more).
- **[Posts](posts.md)** — one link to a Facebook, Instagram, X, TikTok, Reddit or Pinterest post saves every photo and video in it, from the computer or shared from your phone.
- **[Library](library.md)** — your finished videos and music in one view, sorted by what they really are (movies, series, music, videos, podcasts), with a filter, a search and Continue watching: one click plays from where you left off; and the Dannex Player, which plays a download while it comes in.
- **[Movies](movies.md)** — films free to watch, played at once; the story and picture of any film; Continue watching and Watch later.
- **[Convert and send](convert-and-send.md)** — turn a video into an MP3 or an MP4 for phones, and send a file to your phone or to OneDrive, Google Drive, Dropbox or iCloud Drive, by hand or when it finishes.
- **[Torrents](torrents.md)** — magnet links and .torrent files, choosing files, and sharing.
- **[Torrent search](torrent-search.md)** — search torrents DDM found on the BitTorrent DHT, kept on your computer; off until you turn it on.
- **[Torrents and your security](torrent-security.md)** — what others can see, the network switches, blocklists, proxies.
- **[eD2k links](ed2k.md)** — files from the eD2k network's links (eMule's), its servers, and sharing while they download.
- **[Debrid service accounts](debrid.md)** — Real-Debrid, AllDebrid, Premiumize and TorBox: file-host links through your own account.

## Settings

- **[Options](options.md)** — every page of the Options window.
- **[Themes](themes.md)** — the built-in looks (Classic, Native, High contrast, Metro, Adwaita, Breeze, Luna, Aero, Aqua, Emerald), and how to make your own in a text file.
- **[Languages](languages.md)** — the 86 interface languages, numbers and dates, right-to-left layouts, and how to help translate.
- **[Portable mode](portable.md)** — run DDM from a folder or a USB stick without installing it.
- **[Keyboard shortcuts](keyboard-shortcuts.md)** — every key the main window answers, and screen readers.
- **[Command line and automation](command-line.md)** — IDM's command-line switches, the `dannexdownloadmanager-cli` tool, and the automation API other programs can use.
- **[AI assistants (MCP)](ai-assistants.md)** — let Claude, Cursor, VS Code or another MCP assistant list, add, pause and remove your downloads.

## Tutorials

- **[Download a file](guide-first-download.md)** — copy a link, add it, open the file.
- **[Catch downloads from your browser](guide-catch-browser-downloads.md)** — set up the extension so clicked downloads go to DDM.
- **[Download overnight](guide-download-overnight.md)** — queue files and let the Scheduler start them at night.
- **[Resume a broken download](guide-resume-broken-download.md)** — continue after a cut connection, a crash or an expired link.
- **[Keep some speed for everything else](guide-keep-speed-for-everything-else.md)** — cap DDM so browsing and calls stay smooth.
- **[Download a video from a page](guide-video-from-page.md)** — pick a quality and save a video.
- **[Download a whole playlist or channel](guide-whole-playlist.md)** — every video in one quality, with your subtitles, each playlist in its folder.
- **[Carry DDM on a USB stick](guide-usb-stick.md)** — the portable copy, with downloads saved to the stick.
- **[Find a download in a long list](guide-find-in-long-list.md)** — Find, Find Next and column filters.

## Help

- **[Crash reports](crash-reports.md)** — what the crash report window shows when DDM closes unexpectedly or stops responding, what a report contains, and how to send it.
- **[Troubleshooting](troubleshooting.md)** — what to check when a download fails, the browser doesn't hand over a download, or a schedule doesn't start.
- **[The browser and DDM aren't connected](browser-help.md)** — what the extension's toolbar button shows (on, OFF, a red **!**), reason by reason, and how to fix each.
- **[Releases](https://github.com/Riskraptor/dannexdownloadmanager/releases)** — download the latest version.
- **[Report a problem](https://github.com/Riskraptor/dannexdownloadmanager/issues/new/choose)** — or use **Help → Report a problem** in DDM, which fills in your version, system and how DDM was installed for you.

---

> Screenshots in these docs show Windows and the light theme unless noted; on the website each has its dark version beside it. DDM follows the system's dark mode: when Windows (or your desktop) is set to dark, DDM is dark too.
