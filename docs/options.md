# Options

[← Back to docs index](README.md)

Open **Downloads → Options**, or click **Options** on the toolbar. The window has twelve pages on two rows of tabs. **OK** saves your changes; closing the window or pressing **Esc** throws them away.

A control is greyed only while it can't apply: a box under a choice that is off, a button with nothing selected.

## General

![Options on its General page: start with the system, the clipboard, browser integration and the browsers DDM takes downloads from](images/help/options-general.webp)
*General: how DDM starts, and what it takes from the clipboard and the browsers.*

- **Start Dannex Download Manager with the computer** — start DDM when you sign in to Windows. It starts in the notification area, its window hidden, with its downloads, queues and Scheduler running; click its icon (or start DDM again) to show the window. On Linux and macOS it starts with your session the same way; where no notification area shows DDM's icon (some Linux desktops), it starts minimized, and the option's tooltip says so. DDM waits for the notification area up to 30 seconds after making its icon, its window hidden, as a desktop's can come up after DDM at sign-in. Off by default. Greyed in a [portable copy](portable.md), which writes nothing to the registry.
- **Offer to download links copied to the clipboard** — when you copy a link whose file type is on the **File types** page, **Download File Info** opens with it, ready to start (or the download starts at once, with **Show Download File Info first** off). It keeps to archives, programs, music, videos, PDF and any type you added yourself, so copying the address of a picture, a font or a 3D model to use somewhere else never starts a download. On by default.
- **Take downloads from web browsers** — let the browser extension hand downloads to DDM. Turn it off to keep every download in the browser.
- **Confirm before deleting downloads** — ask before taking downloads off the list. On by default; **Don't show this again** in that question turns it off, and ticking it here turns it back on.
- **Keep running when closing the window** — closing the main window hides it in the notification area instead of quitting, and downloads, queues and schedules go on. On by default; unticked, closing quits DDM (so a [portable copy](portable.md)'s folder can then be deleted). If there is no icon for DDM at all — not even behind the ^ hidden icons — the window minimizes to the taskbar instead, so downloads continue and the window stays reachable; an icon behind ^ can be clicked to bring it back, or start DDM again. Greyed where no tray shows DDM's icon (some Linux desktops): closing quits there.
- **Minimize to the notification area** — Minimize hides the main window, and a download's progress window, in the notification area; downloads go on. Off by default, as in IDM: Minimize leaves the window in the taskbar and only the close box hides it in the tray (lists from before 1.0, where it was on by default, have it off once; tick it again if you want it). On, only the window's own Minimize hides it; a click on its taskbar button still minimizes it to the taskbar, as Windows does. Where the tray has no icon, the main window minimizes to the taskbar instead. The close setting above is separate; when it is on, closing hides there too (or minimizes to the taskbar if there is no icon at all). Greyed where no tray shows DDM's icon (some Linux desktops); in a Wayland session the main window stays minimized in the dock, since Wayland can't hide a window.
- **Take downloads from these browsers** — untick a browser to leave its downloads alone.
- **Add browser...** — a browser the list doesn't name (Vivaldi, Thorium, Yandex, Arc…): choose its program (its `.exe` on Windows, its app on macOS), give it a name, and it joins the list with its own box. DDM knows it by the program that starts DDM's helper, whatever browser its User-Agent claims to be. Select one you added and the button becomes **Remove browser** (or press **Delete**).
- **Test browser integration...** — checks, in order, what stands between a browser and DDM, and marks the first thing to fix. **How to fix it** opens that part of [The browser and DDM aren't connected](browser-help.md); **Set it up** registers DDM with the browsers when that is what's missing. Then each browser on this computer: whether its extension is connected now, when it last was, its version and where it came from, and a button for what to do next ([what each line means](browser-help.md)). **Let Chrome and Edge offer the extension by themselves** (on by default) lets them ask you at their next start; nothing is added without your yes. **Add to your browser...** opens the window that adds it (the one DDM offers at each start until you choose **Don't ask again** there).
- **Keys that leave a link to the browser, or give it to DDM → Keys...** — the keys that, held while clicking a link, leave it to the browser (Alt), have DDM download it whatever its type (Ctrl+Alt; Command+Option on a Mac), or have DDM take the file the click leads to and only that one (None as installed: a file host's button that leads to its file through a waiting page). Each can be None, one key, or two or three together; they must differ. The extension's options page sets the same keys. Also **Also take files the browser would open**. See [Keys to force or prevent capture](browser-integration.md#keys-to-force-or-prevent-capture).
- **DDM's commands in the browsers' right-click menu → Edit...** — which of DDM's six commands the browser's right-click menu shows (Download with DDM, selected links, all links, all images, all videos and audio, links from all open tabs), and the sites whose open tabs the last one reads (separate them by spaces; empty: every web page you have open). A browser changes its menu when you next switch to it.
- **DDM's download button over videos in browsers → Edit...** — the download button over videos on web pages: turn it off; show it over videos, over sound players, or both; leave it off media shorter than so many seconds; choose the corner it shows in first; and list the sites it never shows on (separate them by spaces; a name covers its subdomains, `*.example.com` too). See [Browser integration](browser-integration.md#the-download-button-over-videos).

See [Browser integration](browser-integration.md).

## File types

![Options on its File types page: the file types the browser hands to DDM and the sites it leaves alone](images/help/options-file-types.webp)
*File types: what the browser hands over, and the sites left alone.*

- **Take these file types from the browsers** — the file types the browser hands over (and the clipboard picks up). Separate them by spaces; `*` matches any characters, as in `R0*`. **Default** puts the original list back. The list starts with the usual archives, programs and installers (Windows, macOS and Linux ones: DMG, PKG, DEB, RPM, APPIMAGE, MSIX), music and videos, PDF and Office files, AI models and datasets (GGUF, SAFETENSORS, CKPT, PT, ONNX, PARQUET), 3D and CAD files (GLB, FBX, OBJ, STL, BLEND, STEP), design and camera RAW files, ebooks, disk images and split archives. Pages, scripts, plain text and web images are left out on purpose, so saving a picture or a page stays with the browser; add any type you need, or put a single `*` in the box to take every file that has an extension. A list you never changed gains the types a new version adds; one you edited stays as it is.
- **Leave downloads from these sites to the browser** — sites whose downloads stay in the browser, separated by spaces. A name covers its subdomains too (`example.com` covers `dl.example.com`), a `*` stands for any letters (`*.example.*`), and a download started on a page of such a site stays in the browser even when the file comes from another server. **Default** puts the original list back.
- **Leave these addresses to the browser → Edit list...** — addresses whose downloads stay in the browser, one per line; `*` stands for any text (`example.com/private/*`).
- **Don't take files smaller than (KB, 0 = any size)** — smaller downloads stay with the browser (a receipt, an icon). 0, the default, takes any size.

## Save to

![Options on its Save to page: a category, its file types and its folder](images/help/options-save-to.webp)
*Save to: each category's file types and folder.*

- **Category** — choose a category to see and change its settings below.
- **New** — make your own category. **Edit...** changes the selected one: its name, file types, sites and folder. **Only from** keeps a category to certain sites (`example.com`, with its subdomains): it takes the files that come from them, of its file types, or every file when it names no type, and nothing from any other site. A file comes from the page it was found on, whatever server sends it. The built-in categories (Compressed, Documents, Music, Programs, Video) can be renamed, given other file types and deleted like your own; a renamed one keeps its folder. General and Torrents change only their folder.
- **Restore the built-in categories** — brings the built-in categories back as they came, after you renamed, retyped or deleted them.
- **Convert and send...** — what each category's downloads are converted to (MP3, an MP4 for phones…) and sent to (your phone, OneDrive…) once they finish: [Convert and send](convert-and-send.md).
- **File types that go in …** — the file types that go to this category. A built-in category whose types you never changed gains the types a new version adds; one you edited stays as it is.
- **Save … files to** — the category's folder. Type a path or click **Browse**.
- **Remember the last folder chosen for …** — when you pick another folder in **Download File Info**, it becomes the category's folder from then on. On by default. (It sets the first state of **Always save … files to this folder** in that window.)
- **Save every download in General's folder, whatever its category** — one folder for all of them. The categories go on sorting the list, and each keeps its own folder for when you untick this. Off by default.
- **Give files the server's date** — give finished files the date the server reports, not the date you downloaded them.

- **Temporary folder** — empty (the default), unfinished downloads wait in DDM's own temporary folder (`temp` in DDM's data folder), as Internet Download Manager keeps them, so your folders show only finished files. When the file is done it is moved into its folder by renaming it, which is instant. A download to another drive (a second disk, a USB stick) waits in a hidden `.ddm` folder beside its file instead, so it is still a rename at the end and the file never needs its space twice on your system drive; the `.ddm` folder goes when its last download finishes. Type a folder or click **Browse** to keep the part files there until their downloads complete; on another drive than a download's folder, its file is then copied over, checked, and only then put in place under its name (a copy cut off by a full or unplugged drive leaves the part file whole, and the download finishes when you resume it). A download already under way when you change this goes on and finishes where it started. Video pages, galleries and torrents keep their own files where they always do.

## Downloads

![Options on its Downloads page: Download File Info, Download complete and addresses already in the list](images/help/options-downloads.webp)
*Downloads: which windows show, and what an address already in the list does.*

- **How DDM's windows open → Edit...** — two things:
  - How a download's progress window opens when you start or resume it: **Normally** (the default), **Minimized**, or **Hidden in the notification area** (minimized where there is no tray icon to bring it back from), and whether it shows its **Speed Limiter** and **When done** tabs. A queue's downloads always start with theirs hidden; **Show progress** in a download's right-click menu, or **Downloads in progress** in the tray icon's menu, opens one.
  - **Wait while a program is full screen** (on by default) — windows DDM opens by itself, such as **Download complete**, wait while you watch a film or play full screen, give a presentation, or the computer is locked. Downloads go on. What finished meanwhile shows in [one window](download-list.md#several-downloads-finished-at-once) afterwards. Windows you ask for (a link you clicked in the browser) open at once, and so does the countdown before the computer turns off. On a Linux desktop with Wayland, DDM is only told about some full-screen programs (most games) and about the locked screen; on a Mac, a full-screen program has a space of its own, which nothing opens over.
- **Show Download File Info first** — show **Download File Info** for each new download. With it off, downloads start at once, or only join the queue if you tick **Otherwise, add them to the queue without starting**.
- **Show the Download complete window** — show **Download complete** when a file finishes. A download's progress window has the same box for that file alone (**When done**): ticked or unticked there, it counts for that file whatever this one says. **Don't show this again** in **Download complete** unticks this one. Tick it here to have the box back.
- **Start fetching while Download File Info is open** — on by default, so the download is already under way while you choose a folder.
- **Keep the computer awake while downloading** — on by default: the computer doesn't go to sleep by itself while something downloads or a file is being worked on; the screen may go off. A download nothing has come in for five minutes, and a torrent that only shares, don't keep it awake.
- **Ask for the queue on Download Later** — ask which queue; off puts it in the **Main download queue**.
- **Ask for the queue after a batch download** — the same for batch downloads.
- **Resume even if the file's date on the server changed** — for servers that report a new date for the same file each time. Without it, such a server makes every resume start over.
- **When an address is already in the list** — ask, add it with a numbered name, overwrite the old one, or open the finished one / resume the unfinished one. When DDM asks (**Duplicate download link**), it shows the address and which download it already is; **Remember my choice and don't ask again** sets this option to the choice you make.
- **Virus checking → Edit...** — tick **Check downloaded files for viruses**, choose the antivirus program and its arguments (`[FILE]` stands for the downloaded file), and the **File types** to check (programs, installers, archives, disk images and documents that can carry macros by default). Each finished file of those types goes to the program; its answer is its exit code: 0 found nothing, anything else is a problem it reports. The result goes in the download's log, and a problem in its **Download complete** window (or in a message when that window is off). **Use Microsoft Defender** (Windows) fills in Defender's own scanner (`MpCmdRun.exe -Scan -ScanType 3 -File "[FILE]" -DisableRemediation`: it reports and leaves the file where it is); **Use ClamAV** does the same with `clamscan` on Linux and macOS. Each shows only when it is installed.
- **When a download fails, try again** — how often a download that failed on something that passes starts again by itself: **Until it works** (the default), **3**, **10** or **50 times**, or **Never**. It does when the network failed, when the server is down or too busy, and when a site's bot check turned DDM away; for a link that ran out DDM looks for a new one on the page it came from. A missing file or a wrong password stays failed. The **Status** column counts down to the next try, and **Stop Download** ends the waiting. See [When a download fails](connections-and-speed.md#when-a-download-fails). A queue's downloads go by the queue's own number of retries.
- **User-Agent for downloads you add yourself** — how DDM names itself to servers for downloads you add yourself. With **Automatic** ticked (the default), DDM introduces itself as your default browser: the User-Agent that browser sends, at the version you have installed (Chrome, Edge, Brave, Opera, Vivaldi, Firefox or Safari). The box shows it, and pointing at it names the browser. When DDM doesn't recognise your default browser, it sends a current Chrome's. Untick **Automatic** to type your own; tick it again to go back. Downloads from the browser use that browser's own User-Agent. If a site turns a browser's User-Agent away (it refuses it, or hangs up without answering), DDM asks once more with its own.

## Connection

![Options on its Connection page: connections per download, the network adapter and per-server exceptions](images/help/options-connection.webp)
*Connection: how many connections, through which network adapter.*

- **Each download uses up to** — how many connections each download may use, from 1 to 32 (8 by default). Type the number or use the arrows.
- **Allow more than 32 connections** — raises the most to 128, for the number above and for the exceptions. Most servers allow far fewer from one address; DDM notices and asks those for fewer. Turned off again, any higher number comes back to 32.
- **Sites with settings of their own** — what downloads from one site are asked with, instead of what Options says for all of them. **New** adds a site, **Edit** and **Delete** change or remove the selected one. What you leave empty stays as for every other site:
  - **Server** — its name (`example.com`), or `*.example.com` for that one and every server under it.
  - **Connections** — how many connections its downloads use.
  - **User-Agent** — how DDM names itself there, the browser's downloads included.
  - **Proxy** — none, the system's, or one of its own (`http://`, `https://`, `socks4://` or `socks5://`, with `user:password@` before the server when it asks for a login). It wins over the browser's and over **Proxy / Socks**.
  - **Headers** — sent with each request to that site, one on a line (`X-Api-Key: …`). No other server gets them, not even when the site redirects there, and a download that began over HTTPS never sends them without it. On disk they are encrypted, as your passwords are.
  - **Take its certificate** — only there when you allowed the server's own certificate (see [A server with its own certificate](connections-and-speed.md#a-server-with-its-own-certificate)); untick it to have DDM refuse it again.

  Rows marked **(auto)** are limits DDM learned by itself from servers that refused more connections. They can't be edited and fade away by themselves. The **Exceptions** of earlier versions are in this list.
- **Internet connections...** — one download over several internet connections at once: Wi-Fi, a cable, a phone. Off by default. For each connection: whether downloads use it, its speed limit, its data limit a day, a week or a month, its name and colour. See [Several internet connections at once](connections-and-speed.md#several-internet-connections-at-once).
- **On a metered connection, hold files over** — on a connection whose data is counted or paid for (a phone's hotspot, mobile data, one you marked as metered in the system), files bigger than this (100 MB) wait, and go on by themselves on another connection. Right-click a waiting one and choose **Download anyway** to start it now. While this is on, what DDM gets for itself waits too: the video helpers and newer versions of them, unless you ask for a video. macOS doesn't tell DDM whether a connection is metered.
- **Download limits** — at most a set amount in any few hours. The same setting is in the Scheduler; see [Queues and the Scheduler](queues-and-scheduler.md#download-limits).
- **DNS** — which DNS turns the servers' names into addresses for DDM's downloads, its own downloads (helpers, updates) and FTP. **The system's DNS** is the default (on Windows 11 it can already be encrypted, in Windows' own network settings). Or pick **Cloudflare**, **Google**, **Quad9**, **AdGuard** or **NextDNS**, or **Another DNS...** to type your own; **Settings...** chooses how it's asked:
  - **DNS over HTTPS** (the default) or **DNS over TLS**: encrypted, so nobody on the way sees or changes the names you look up.
  - **Plain DNS**: not encrypted. DDM asks it over TCP, never UDP, so it never needs a firewall exception.
  - For your own DNS: the servers' IP addresses, the name their certificate shows (TLS), or the `https://` address (HTTPS, with its IP addresses if you know them: needed while a [network adapter](#proxy--socks) is chosen, as DDM then doesn't ask the system for the server's own name). NextDNS takes your configuration ID.
  - **If it can't be reached, use the system's DNS**: off by default, so a DNS that doesn't answer stops the download with a message naming it rather than quietly showing your lookups to the system's DNS. A name the DNS says doesn't exist never falls back (that would undo a filtering DNS).
  - **Test** asks it for github.com and shows how long it took.

  The names in your hosts file, and local names (single words, `.local`, `.lan`, `.home.arpa`, `.internal`, `localhost`), stay with the system's DNS. Video pages and image galleries (read by DDM's helper programs) use the DNS you chose only while a [network adapter](#proxy--socks) is chosen; otherwise, like torrent trackers, they use the system's. With a proxy, the proxy looks up the names of the sites it reaches for you.

More in [Connections and speed](connections-and-speed.md).

## Proxy / Socks

![Options on its Proxy / Socks page](images/help/options-proxy.webp)
*Proxy / Socks: no proxy, the system's, or your own.*

In DDM 2.4 and earlier, **No proxy** followed the system's proxy while **Use the browser's proxy…** was ticked. If that was your choice, DDM now shows it as **Use system settings**, which does the same.

- **No proxy** — connect straight to the server, even when the system has a proxy set, for video pages and galleries too.
- **Use system settings** — the default, as in browsers: use the system's proxy, and connect directly when none is set there. That means Windows' or macOS' settings, or on Linux the `https_proxy`, `http_proxy` and `all_proxy` variables of your session (on Windows such variables, which developers' tools may leave behind, count for nothing here). The proxy in use now is written beside the choice, with the variable it comes from if one gives it.
- **Use a configuration script** — the proxy auto-config (PAC) script your network gives: type its address (`http://…/proxy.pac`, or a file). DDM fetches it and asks it which proxy each download goes through (`PROXY`, `SOCKS` or `DIRECT`), as browsers do; of a secure (`https`) address it is told the server only. Until it has been fetched, or if it can't be, DDM uses the system's settings, and asks for the script again every 30 seconds until it comes; then it reads it again every hour, so a changed script is followed.
- **Use this proxy server** — type the proxy's address, **Port**, and a **User name** and **Password** if it needs them, and keep ticked the protocols it is for (**http**, **https**). Choosing it ticks both when neither is: a proxy for neither would carry no download, and every download would go straight to its server. **Advanced / Socks...** chooses the proxy's kind: an **HTTP proxy** (the default), an **HTTPS proxy** (reached over TLS), **SOCKS 4** or **SOCKS 5**, and for SOCKS whether the proxy looks the servers' names up itself (**DNS through the proxy**, so your computer asks no DNS for them), with the address, port and login. The address then shows its kind (`socks5h://host`); you can also type it that way.
- **Get System** — fill in the manual fields from Windows' proxy settings (on Windows).
- **Use the browser's proxy for the downloads it hands over…** — on by default. A download DDM takes from the browser goes through the proxy the browser used for it. That's the one a VPN or proxy extension set, the browser's own manual proxy, or its proxy auto-config script. Without it, the download would leave from your own address, and content limited to the VPN's country, or to its address, would fail. The browser extension reads that proxy and hands it to DDM with each download, once you switch on **Download through this browser's VPN or proxy** in the extension's options page, under **More** (right-click its toolbar button → **Options**; Firefox asks you once; Chrome, Edge, Brave, Opera and Vivaldi ask nothing more: see [A VPN or proxy extension](browser-integration.md#a-vpn-or-proxy-extension)).
  - A proxy that asks for a login the VPN extension gives itself can't be shared: no other program has that login. The download then stops and says so, rather than going without the proxy. Use the VPN's own app, or choose its adapter under **Network adapter**.
  - In Firefox, DDM sees the proxy the browser's own request for the file took, including the ones a VPN extension picks for each request. In Chrome and the other Chromium browsers, it sees the browser's proxy settings: the server for the download's scheme (honouring their bypass list) or their proxy auto-config script.
  - When the browser used no proxy, the download goes as chosen above.
- **Network adapter** — **Any (the system chooses)** is the default. Pick an adapter, usually your VPN's, and every connection DDM opens goes out through it, or not at all. That covers downloads, FTP, torrents, video pages and image galleries, the DNS you chose, DDM's own downloads and the update check. It works as a kill switch: when the adapter disconnects, or the VPN is switched off, nothing goes out through your normal connection. Running downloads stop with "… is not connected" and start again when the adapter is back. The line under the list shows the adapter's address, or that it isn't connected.
  - How it holds: Windows binds the adapter's own address. Windows then sends those packets only through that adapter (its strong host model). Linux binds the device itself (Linux 5.7 or newer), and macOS binds the interface. An address of a kind the adapter doesn't have (IPv6 on an IPv4-only VPN) is refused, not sent around it.
  - The system's DNS asks the names in its own way, and Windows may ask over every adapter. To keep the names inside the adapter too, choose a DNS under [Connection](#connection) → **DNS**: DDM then asks it through the adapter.
  - Video pages and image galleries: DDM's video and gallery helpers, and the joining and converting helper the video helper starts, can't be held to an adapter themselves, so while one is chosen DDM gives them a proxy of its own on this computer (`127.0.0.1`, with a password only they get). DDM opens their connections through the adapter, as it opens its own, and looks the names up with the DNS you chose. When the adapter disconnects, their connections close and the downloads stop with the others. Video formats that can't go through a proxy (RTMP, RTSP, MMS, FTP) are refused rather than sent around it.
  - Not held to the adapter yet, so they don't start while one is chosen: `ftps://` (implicit TLS; `ftp://` with TLS is fine), and [Reach this computer from anywhere](#remote), which comes back when you choose **Any** again. Your phone still reaches DDM on your local network: that traffic stays on it.
  - Connections to this computer itself (`localhost`) aren't bound. A proxy on this computer carries the downloads, and where it sends them is up to it.
  - On macOS a VPN that reconnects may get a new interface (`utun5` instead of `utun4`): pick it again.
- **Use passive mode for FTP** — on by default: for FTP downloads DDM opens the data connections itself (passive mode), which works through routers and firewalls. Turn it off only for a server that needs active mode (the server connects back to you). FTP never goes through the proxy above. See [FTP and FTPS](adding-downloads.md#ftp-and-ftps).

## Sites Logins

![Options on its Sites Logins page: a list of sites with their user names](images/help/options-logins.webp)
*Sites Logins: a user name and password per site.*

User names and passwords for sites that ask for them. **New** adds a row: the site (with a path if the login is only for that folder and what is in it), the user name and the password. The entry closest to a download's address is used; one written with `https://` goes over encrypted connections only. **Edit** and **Remove** change or delete the selected row. DDM uses the login for every download from that site. A login typed in **Add URL** (**Log in to the server**) takes priority for that one download.

The passwords (these, the proxy's and the debrid accounts') are kept in the system's keychain: Windows Credential Manager, the keyring on Linux (Secret Service: GNOME Keyring, KeePassXC and others) or the macOS keychain; DDM's settings keep only a reference. A locked keyring is never unlocked for DDM: without one, they stay in DDM's settings, sealed for your Windows account on Windows. **Options → Accounts** says where they are. A [portable copy](portable.md) keeps them in its own folder.

**Cookies for video sites** — for videos that play only when you're signed in (YouTube's "Sign in to confirm you're not a bot"):

- **Off** (the default) — DDM gets cookies only from the browser's extension, when you use the button over a video.
- **From browser** — DDM reads the chosen browser's cookies on this computer (Firefox, Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Whale; Safari on macOS) for every video it looks up or downloads, pasted addresses included. When the extension passed the page's own cookies, those are used instead. **Profile (optional)**: a profile's name or folder (**...** chooses one); empty, the one used last. Chrome, Edge and Brave lock their cookies on Windows: Firefox works. See [Sites that want you signed in](video.md#sites-that-want-you-signed-in).

## Accounts

![Options on its Accounts page: debrid service accounts](images/help/options-accounts.webp)
*Accounts: your debrid accounts.*

Your debrid service accounts (Real-Debrid, AllDebrid, Premiumize, TorBox; experimental): **Add...** signs in by code in the browser or with your API token or key; a link from a host the service supports is then downloaded through it. The list's order is the order accounts are asked. See [Debrid service accounts](debrid.md).

## Sounds

![Options on its Sounds page: a sound for each event](images/help/options-sounds.webp)
*Sounds: a sound for each event.*

Play a sound for **Download complete**, **Download failed**, **A queue starts** and **A queue stops or is done**. Tick an event, select it, click **Browse...** to choose a `.wav` file, and **Play** to hear it. The **Delete** key clears the selected event's sound.

- **A queue starts** — a queue started by hand, at its time in the Scheduler, or as DDM starts (its **Start when Dannex Download Manager starts**).
- **A queue stops or is done** — a queue stopped by hand, at its stop time, by **Stop All**, or because it has nothing left to download.

## Regional

![Options on its Regional page: the system's way of writing dates and times, or your own](images/help/options-regional.webp)
*Regional: dates and times as the system writes them, or your own way.*

How dates, times and speeds are written in the list of downloads, the Scheduler and Statistics, and the languages you want subtitles in.

- **As the language and the system's region write them** (the default) — the way DDM's language writes them (German `19. November 2026`, `23:00:00`), or Windows' region settings (Settings → Time & language → Region) when your region is in that same language. In English, the system region's date order and clock, and the list keeps IDM's own date text.
- **My own way** — choose the **date order** (day, month, year; month, day, year; or year, month, day), a **12- or 24-hour clock**, and the **first day of the week** in the Scheduler's calendar. **Example** shows the result.

**Show speeds in** — **Bytes (KB/sec, MB/sec)**, the default, or **Bits (kbit/s, Mbit/s)**, as internet plans name theirs: a 100 Mbit/s line then shows as 100 Mbit/s, not as 12 MB/sec. It changes every speed DDM shows; speed limits are still typed in KB/sec.

**Subtitles with videos** — the languages ticked already in the **Subtitles** list of every video, playlist and subscription. You can change them there each time.

- **Preferred languages** (none by default) — tick as many as you want; **More languages...** has them all, with a search box. A video gets those it has.
- **Automatic ones where there are no others**, in the same list — where the uploader gave no subtitles in a language, take the site's own, made from speech or translated.
- **Put them into the video** — inside the file, as tracks you switch on in the player, instead of beside it.

## Archives

![Options on its Archives page: extracting archives when they are downloaded, and Link grabber's look-ups](images/help/options-archives.webp)
*Archives: extract when downloaded, and where the files go.*

Archives (zip, 7z, rar, tar, gz, xz), and [Link grabber](link-grabber.md).

- **Extract archives when their download completes** (off by default) — every archive downloaded, as soon as it (or a split archive's last volume) is in. A split archive in Link grabber has its own **Extract when done**.
- **Then move the archives to the Recycle Bin** (off by default; the Trash on macOS and Linux) — after a successful extraction only. This is also the default of a new package's **Delete archives after extracting**.
- **Keep the passwords that open archives, and try them first** (on by default) — the password of a locked archive, once it opened one, is kept and tried on the next locked archive before DDM asks. They are kept as the sign-ins' passwords are ([Sites Logins](#sites-logins)), the last 30; untick to forget them. One archive's password can be left out with the box in the window that asks for it.
- **Test finished archives, and get a ZIP's damaged parts again** (on by default) — an archive that DDM doesn't extract is read through once it is downloaded, to see that nothing in it is damaged. When part of a ZIP is, DDM downloads that part again by itself, not the whole file. An archive that stays damaged says **Damaged** in the list, and DDM tells you. Archives over 4 GB and those a password locks aren't tested; 7z and RAR archives need 7-Zip for it.
- **What an archive holds goes** — into a folder named after it when it holds several things (the default), always into such a folder, or straight into the archive's folder.
- Whether **7-Zip** was found: 7z and RAR archives need it.
- **Look links up when they arrive (name, size, online)** — Link grabber asks each server about its file (on by default).
- **Hide web pages** — Link grabber's default for the same box (on).

## Remote

![Options: Remote](images/options-remote.webp)

Control DDM from your phone or another computer on the local network: see
[Control DDM from your phone](remote-control.md).

- **Let phones and computers on the local network control DDM** (off by default).
- **LAN Boost: share downloads with your other DDMs** (off by default): your paired DDMs at home
  give each other the files they have or are downloading. See [LAN Boost](lan-boost.md).
- **Automation API: let programs on this computer control DDM** (off by default): scripts,
  `dannexdownloadmanager-cli` and AI assistants (through DDM's MCP server) can list and search your
  downloads, start, pause and delete them, and start or stop queues. Adding a link works either
  way. It is the same switch as `dannexdownloadmanager-cli api on` and `api off`, and applies when
  you click OK. See [Command line and automation](command-line.md#the-automation-api).
- **Listen on** — every local network address (the default), this computer only, or one address.
- **Port** — 8463 by default.
- **Status** — what it is doing, the address to open on the phone, and the certificate's
  fingerprint.
- **Paired devices** — **Pair a device...** shows a QR code and a code; **Pair with DDM...** pairs
  another computer's DDM for LAN Boost; **Remove** unpairs the device selected, at once.
- **Files and reach...** — **Reach this computer from anywhere** (on by default) and its **Relay
  server**: empty, iroh's public relays carry the encrypted data when the phone can't connect
  directly; or the `https://` address of a relay you run yourself (iroh-relay). A box framed in
  red holds something that isn't a relay's address, and the public relays are used until it is.
  It stays off while a [network adapter](#proxy--socks) is chosen, and the window says so.
  Then where files from phones go, and what was sent to them. See
  [Control DDM from your phone](remote-control.md#from-anywhere).

## eD2k

The eD2k network's settings, for [eD2k links](ed2k.md).

- **Servers** — the eD2k servers DDM asks for a file's sources, tried in order (none at first). Type one as host:port and click **Add**; **Remove** takes away the one selected.
- **Add the servers of a server list (server.met) at** — a server list's web address; **Update** downloads it and adds its new servers.
- **Port** — the TCP port other eD2k clients connect to (4662 by default).
- **Take incoming connections (high ID)** (on by default) — other clients can connect to DDM, and many more can be downloaded from. Windows may ask to let DDM through its firewall.
- **Upload limit (KB/s, 0 = share nothing)** — 32 by default: the checked parts of a file are shared while it downloads, at most this fast.
- **Open eD2k links with Dannex Download Manager** (off by default) — DDM opens eD2k links clicked anywhere. The line under it says which app opens them now.

## Questions you turned off

Each **Don't show this again** (or **Don't ask again**) can be undone:

- **Download complete** — tick **Options → Downloads → Show the Download complete window**.
- The question before removing downloads — tick **Options → General → Confirm before deleting downloads**. While it is off, **Remove** does what you last answered: with or without the files.
- The offer to add DDM to your browser — **Options → General → Test browser integration... → Add to your browser...** opens it again.

## Take your settings to another computer

**Tasks → Export → DDM settings...** saves DDM's settings to a file; **Tasks → Import → DDM settings...** reads one.

- The file holds no passwords, sign-ins or keys unless you tick **With my passwords, sign-ins and keys**. They are then locked with a password you choose (at least eight characters), and nobody can open them without it, DDM included. An address with a login in it (a blocklist's, a proxy's) is saved without the login, and whole in the locked part; a private tracker's address is in the locked part only. Your downloads aren't in the file.
- Nothing changes before you say so: DDM lists each setting that differs, as it is here and as it is in the file, and you tick the ones to take.
- A setting that lets other devices or programs in, changes the way to the internet or runs a program is listed but not ticked, and so are folders this computer doesn't have and addresses whose login isn't in the file.
- The window's place, the lists and what DDM learned about this computer stay out of the file.

## Elsewhere

A few settings live outside this window:

- **Downloads → Speed Limiter → Settings...** — speed limits. See [Connections and speed](connections-and-speed.md#speed-limiter).
- **Tasks → Torrent settings...** — sharing and file associations. See [Torrents](torrents.md#torrent-settings).
- **View → DDM tray icon** — the icon's look, **A click shows the running downloads**, and **Key that shows or hides DDM...**. See [The tray icon](getting-started.md#the-tray-icon).
- **View → Follow the system's dark mode**, **Always dark**, **Theme**, **Draw with**, **Interface size** and **Language**. See [Getting started](getting-started.md#themes) and [Troubleshooting](troubleshooting.md).
- **Help → Check for updates...** — **Check for updates at every start** is in that window.

## Next steps

- [Connections and speed →](connections-and-speed.md)
- [Browser integration →](browser-integration.md)
- [Languages →](languages.md)
