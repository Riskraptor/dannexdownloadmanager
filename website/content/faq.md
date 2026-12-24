# Questions and answers

Each question becomes its own page (faq/<id>.html) and an entry of faq/index.html; groups are the
level-two headings. Answers link to the full help page. Built by tools/website/build.py.

## About Dannex Download Manager

### Is Dannex Download Manager really free? {#is-it-free}

Yes, completely. Dannex Download Manager (DDM) is free and open-source software under the GNU General Public License, version 3. There is no trial period, no paid edition, no registration key, no nag screen and no ads, and there never will be. You may use it at home or at work, copy it and give it to others.

### Is it a copy or a crack of Internet Download Manager? {#is-it-idm}

No. DDM is an independent program written from scratch in Rust, with no connection to Tonec Inc., the makers of Internet Download Manager (IDM). It contains none of IDM's code or artwork. Its windows are laid out the way IDM users expect, so you can switch without learning anything new — and because DDM is free, there is nothing to crack. Please don't download "cracked" download managers: they are a common way to spread malware.

### How is DDM different from IDM? {#ddm-vs-idm}

The layout is familiar on purpose: the toolbar, the categories, the download list, the progress window with every connection, queues and the scheduler. The differences: DDM is free and open source, downloads BitTorrent and magnet links in the same list, finished faster in [our benchmark](/benchmark.html), speaks 86 languages and has builds for Linux and macOS. IDM is the more mature product, refined over many years. See the full [comparison](/idm-alternative.html).

### Is it safe? Does it contain adware or spyware? {#is-it-safe}

DDM contains no adware, spyware, bundled offers or tracking. Its whole source code is public, so anyone can check what it does, and every release is built from that code by GitHub's servers, where the build can be inspected. The helper programs it can fetch for videos are verified before they run, against their publishers' signing keys or published checksums. Download DDM only from [this site](/download.html) or the project's GitHub releases.

### Does DDM collect my data? {#privacy}

No. DDM has no accounts, no analytics and no telemetry. It connects to the servers you download from and, each time it starts and once a day while it runs, asks GitHub whether a newer version exists (you can turn that off in Help → Check for updates). The browser extension talks only to DDM on your own computer. The details are in the [privacy policy](/privacy.html).

### Who makes Dannex Download Manager? {#who-makes-it}

DDM is made by its contributors on [GitHub]({{REPO}}). It is free software under the GNU GPL, version 3, and open to contributions from anyone. Bug reports, translations and code are all welcome.

## Installing

### Which systems does it run on? {#systems}

Windows 10 and 11, 64-bit, is the main platform. Builds for Linux (AppImage, .deb, .rpm and .tar.gz) and macOS (.dmg) come with every release too; today's are marked experimental. Linux is checked on GNOME, KDE Plasma, Xfce and Cinnamon, in Wayland sessions too, and its packages in clean Ubuntu, Debian and Fedora systems. Still to come there: the Flatpak Firefox isn't checked yet, and screen readers (Orca) don't read DDM's windows yet. macOS stays experimental. Phones and tablets have [DDM for Android](/android.html). See [Windows, Mac and Linux](/features/systems.html) and [Download](/download.html).

### Is there a phone app? {#android}

Yes: DDM for Android, free, for phones and tablets with Android 6 or later. It downloads on the phone (several connections, resume, Wi-Fi only if you like, a schedule), plays torrents while they download in Dannex Player, and, once paired with the DDM on your computer by scanning a QR code, adds downloads to the computer, plays its files and sends files both ways, at home or away. From version 2.5 it also has a browser of its own that lists the videos, songs and files a page holds, saves videos and whole playlists without the computer, and runs queues that start while the app is closed. It isn't on Google Play yet: get it from [DDM for Android](/android.html).

### Does it run on Windows 7 or 8? {#windows-7}

No. DDM needs Windows 10 or 11, 64-bit. The Rust toolchain it is built with no longer supports Windows 7 and 8, and neither does Microsoft.

### Can I use it without installing it? {#portable}

Yes. The portable download is a zip: unzip it anywhere, a USB stick included, and run it. Your downloads list and settings stay in its own `data` folder, so nothing is written to the computer. See [Portable mode](/help/portable.html).

### Can I bring my download list over from IDM? {#import-from-idm}

Yes. In IDM, export your list as an `.ef2` file (its **Tasks → Export** menu). In DDM, choose **Tasks → Import → From an IDM list (.ef2)** and pick that file: every download comes over with its address, referrer and cookies. A plain text file of links works too. See [Adding downloads](/help/adding-downloads.html).

### How do I uninstall it? {#uninstall}

Open Windows **Settings → Apps**, find Dannex Download Manager and choose Uninstall. The uninstaller asks whether to delete your download list and settings as well. Files you downloaded are never touched. For the portable copy, delete its folder. On Linux, remove the package with your package manager, or delete the AppImage; [Uninstall on Linux](/help/getting-started.html#uninstall-linux) says what stays in your home folder and how to remove it.

## Browsers

### Which browsers does it work with? {#browsers}

Firefox, Google Chrome, Microsoft Edge, Brave, Opera and Vivaldi, through the DDM browser extension (from the Chrome Web Store, and for Firefox from addons.mozilla.org), and browsers built on them: Zen and LibreWolf, Helium. The extension hands downloads to DDM with their cookies and referrer, so files behind a sign-in still work, and it adds **Download with DDM** to the right-click menu and a **Download video** button over videos. See [Browser integration](/help/browser-integration.html).

### How do I install the browser extension? {#install-extension}

Install DDM with the setup and keep **Set up browser integration** ticked. In Chrome, Edge, Brave, Opera and Vivaldi, add the extension from the Chrome Web Store: DDM's **Add Dannex Download Manager to your browser** window opens its page, where **Add to Chrome** installs it, and the browser keeps it up to date. In Firefox, add it from addons.mozilla.org (**Add to Firefox**); Firefox keeps it up to date too. The [tutorial](/help/guide-catch-browser-downloads.html) walks through each.

### Why doesn't DDM take over my download? {#not-catching}

Check four things: the extension is installed and turned on; **Options → General → Take downloads from web browsers** is on and your browser is ticked; the file's type is in **Options → File types**; and the site isn't in the list of sites DDM leaves alone. Right-click a link and choose **Download with DDM** to send any file whatever its type. More in [Troubleshooting](/help/troubleshooting.html).

### Can I download without the browser extension? {#without-extension}

Yes. Copy a link to a file and DDM offers to download it at once (**Options → General → Offer to download links copied to the clipboard**, on by default). You can also paste links into **Add URL**, drag them onto the drop target, add a whole batch, or use the command line. See [Adding downloads](/help/adding-downloads.html).

## Downloading

### Why is DDM faster than a browser? {#why-faster}

A browser fetches a file over one connection. DDM asks the server for several parts of the file at once, up to 32 connections (128 if you allow it), and keeps re-splitting: when a connection finishes its part, it takes over half of the biggest part still left, so no slow connection holds up the end. It also remembers servers that refuse extra connections and stops asking them. See [Connections and speed](/help/connections-and-speed.html).

### Is DDM really faster than IDM? {#faster-than-idm}

In our lab, yes, in all seven tests we ran: IDM 6.42 and DDM at their defaults, on the same PC, downloading the same files from the same test server in turns. A 1 GiB download over a fast link took DDM 1.0 s and IDM 5.5 s, 5.4 times faster; where a server allows only two connections DDM was 1.3 times faster. Much of IDM's extra time is the three seconds it takes before the first byte. Your line, the server and the file decide how much of that you see. Every run, the PC and the raw data are in [the report](/benchmark.html#report).

### How many connections does it use? {#connections}

Eight per download by default, and up to 32 if you choose in **Options → Connection**, or 128 after ticking **Allow more than 32 connections** there. DDM uses fewer when a server allows fewer, and only one when a server can't send parts of a file at all.

### What happens when I download a finished file again? {#redownload}

**Redownload** replaces it under the same name, as IDM does, instead of saving a second copy as "name (1)". The old file stays as it is until the new copy is complete, so if the new download fails or you stop it, you still have the old one. A new download whose name is already taken in the folder still gets the next free name. See [The download list](/help/download-list.html#opening-a-download).

### Can it resume broken downloads? {#resume}

Yes. DDM writes its progress as it goes, so after a lost connection, a crash or a restart it carries on where it stopped. Before resuming it checks that the file on the server hasn't changed. When a download address has expired, **Refresh download address** lets you give it a fresh one and keep the data. See [Resume a broken download](/help/guide-resume-broken-download.html).

### Can one download use two internet connections at once? {#several-networks}

From version 2.5, yes. A computer with Wi-Fi and a cable, or a phone sharing its data, can download one file over all of them together, each bringing its own parts. It is off until you turn it on in **Options → Connection → Internet connections...**, and a connection whose data costs money can have its own speed limit and allowance. Two connections to the same router share one line, so they are no faster together. See [Several connections at once](/features/several-networks.html).

### Can I limit the download speed? {#speed-limit}

Yes: for one download from its progress window, or for everything with **Downloads → Speed Limiter**. See [Keep some speed for everything else](/help/guide-keep-speed-for-everything-else.html).

### Can it download overnight or on a schedule? {#schedule}

Yes. Put downloads in a queue and let the Scheduler start it at a set time, stop it at another, and even shut down or put the computer to sleep when the queue is done. See [Download overnight](/help/guide-download-overnight.html).

### Does it support FTP? {#ftp}

Yes: `ftp://`, and FTP over TLS both ways (`ftpes://` and `ftps://`), with several connections at once, resume, and logins from the address or from Sites Logins. See [Adding downloads](/help/adding-downloads.html#ftp-and-ftps).

### Does it support proxies? {#proxy}

Yes: HTTP and SOCKS proxies, and proxy auto-config (PAC) scripts, in **Options → Proxy / Socks**. See [Options](/help/options.html). To keep every download on a VPN, see [Network adapter](/features/network-adapter.html).

## Video and torrents

### How do I download a video from YouTube or another site? {#download-video}

Point at the video in your browser and click the **Download video** button that appears over it, or paste the page's address into **Tasks → Download video from a page**. DDM lists every quality the site offers, with sizes; pick one and it downloads like any file. It reads thousands of sites. Download only videos you have the right to. See [Download a video from a page](/help/guide-video-from-page.html).

### Can it download a video's subtitles? {#subtitles}

Yes, in as many languages as you like. When a video has subtitles, the **Subtitles** list in the video window offers them: tick the uploader's languages and the site's automatic captions together (never the site's machine translations). They're saved beside the video as `.srt` files, or put inside it with **Put them into the video**. See [Subtitles](/help/video.html#subtitles).

### Can I watch a video before it has finished downloading? {#play-while-downloading}

Yes. A torrent plays in the Dannex Player while it downloads, and from version 2.5 a video or a song from the web does too: click **Play while downloading** in its progress window. DDM fetches the part you watch first, wherever you go in it. See [Dannex Player](/features/player.html).

### Where do the films on the Movies page come from? {#movies}

The **Movies** page, new in version 2.5, plays only films in the public domain and films published under an open licence, streamed from the Internet Archive while they download. Every other film or series can be searched and read about, with its picture and story from The Movie Database (TMDB), but DDM offers no way to watch it unless it is already in your Library. This product uses the TMDB API but is not endorsed or certified by TMDB. See [Movies](/features/movies.html).

### Can it download from Netflix or other paid streaming services? {#drm}

No. DDM doesn't break copy protection (DRM), by design. Videos that are protected stay protected. See also [what DDM is made for](/intended-use.html).

### Does it download torrents? {#torrents}

Yes, built in: open a `.torrent` file or paste a magnet link, tick the files you want in the folder tree, and the torrent downloads in the same list as everything else, with its peers, trackers and pieces one tab away. See [Torrents](/help/torrents.html).

### Does it keep uploading after a torrent finishes? {#seeding}

No, unless you want it to. While a torrent downloads it trades pieces with other people, as every torrent client does. When it finishes, it stops, like any other download. Turn on **Keep sharing torrents after they finish** in Options if you'd like to give back.

## Help and more

### Is DDM available in my language? {#languages}

Very likely: DDM speaks 86 languages, every display language Windows 11 offers, chosen on the first start or any time in **View → Language**. Arabic, Hebrew, Persian, Urdu and Uyghur are laid out right to left. See [all the languages](/languages.html) and how to help improve yours.

### Can other programs or scripts control DDM? {#automation}

Yes. DDM accepts IDM's familiar command-line switches, comes with `dannexdownloadmanager-cli` for downloads from a terminal, and has a local, token-protected automation API that can list, pause, start and remove downloads. The API is off until you turn it on. See [Command line and automation](/help/command-line.html).

### Can my AI assistant use DDM? {#ai}

Yes. DDM comes with an MCP server, `dannexdownloadmanager-mcp`: add it to Claude Desktop, Claude Code, Cursor, VS Code or another assistant that supports MCP, and you can ask it in your own words to list, add, pause, resume or remove downloads. It works with the DDM on your computer only, and needs the automation API on. See [AI assistants](/help/ai-assistants.html).

### How do I report a bug or ask for a feature? {#report-bug}

Use **Help → Report a problem** in DDM: it opens the bug report form on GitHub with your version, system and language filled in. Or [open the form]({{REPO}}/issues/new?template=bug.yml) yourself. Security problems go privately through the [security page](/security.html).
