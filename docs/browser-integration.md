# Browser integration

[← Back to docs index](README.md)

With the DDM extension, clicking a download link in your browser hands the download to DDM. DDM gets the address together with the page it came from (the referrer), your cookies for the site and the browser's User-Agent, so downloads that need you to be signed in still work. It also gets the address the browser's own download had reached: when a site refuses DDM the link itself (a one-time link the browser has already used, or a site that lets only browsers ask for its links), DDM goes on from there once, without your cookies if it is another site. When a site's bot check (Cloudflare's, for one) or its refusal of programs (FileHippo's *412 Precondition Failed*) turns DDM's own connection away, DDM asks once more connecting the way your browser does (the same handshake, settings and order of headers), with your browser's User-Agent and its cookies for that site only, and downloads that way, over as many connections as the site lets in; your proxy, network adapter and speed limits apply as usual. It solves no challenge: a site that still wants one answered refuses again, and DDM says *this site lets only browsers through*, with a way to hand the download back to the browser (see [A site that lets only browsers through](#a-site-that-lets-only-browsers-through)).

The extension works in **Google Chrome**, **Microsoft Edge**, **Brave**, **Opera** and **Vivaldi**, in **Firefox** 140 or later, and in **Safari** 17 or later on a Mac (see [Safari](#safari-macos)).

Browsers built on them work too: Chromium and Helium take the extension as Chrome does, Brave Origin as Brave does, Zen and LibreWolf as Firefox does. On Windows, Zen has a bug of its own (see [The browser and DDM aren't connected](browser-help.md#not-installed)).

## Set it up

Browser integration has two parts: a small helper program that the browser talks to, and the extension itself.

1. Install DDM with the setup and keep **Set up browser integration (Chrome, Edge, Brave, Firefox)** ticked. This registers the helper. (The portable copy can't do this; see [Portable mode](portable.md).) On Linux and macOS DDM registers it itself, each time it starts, for the browsers installed then.
2. Add the extension to each browser you use, as below. Chrome, Edge, Brave, Opera and Vivaldi take it from the Chrome Web Store, Firefox from addons.mozilla.org. For a browser that can't use its store, it also comes with DDM, in the `extension` folder where DDM is installed, and as its own download with every release. Until a browser's extension has reached DDM, DDM's **Add Dannex Download Manager to your browser** window opens at each start (and from the setup's last page, **Add Dannex Download Manager to my browser**): it lists the browsers it found, and **Add the extension** opens its page in the store (Firefox: on addons.mozilla.org). **Don't ask again** stops the window.

![Add Dannex Download Manager to your browser: each browser found, with a button to add the extension to it](images/help/browser-offer.webp)
*DDM's own window lists each browser it found, with the way to add the extension to it.*

### Firefox

Firefox 140 or later is needed. Open [Dannex Download Manager on addons.mozilla.org](https://addons.mozilla.org/firefox/addon/dannex-download-manager/) (DDM's **Add Dannex Download Manager to your browser** window opens it) and click **Add to Firefox**: it installs for good, and Firefox keeps it updated. Zen and LibreWolf install it from the same page.

If you added it before from DDM's folder (`extension\ddm-firefox.xpi`), remove that copy in `about:addons` and add it from its page instead: only that one updates itself.

**Firefox for Android** takes the same extension. A phone has no DDM, so on its own it leaves
downloads to Firefox. With [Dannex for Android](https://dannex.kavangi.co.ke/android.html) on the
phone, switch on **Send downloads to Dannex on this phone** on the extension's page (tap its item
in Firefox's menu): each file Firefox would download then opens in the app's sheet, where you
download it on the phone or send it to a paired computer. Firefox asks before it opens the app
(**Settings → Open links in apps → Always** stops the question). Downloads in private tabs, and
those a form sends, stay in Firefox. Or pair the extension with a computer's DDM (**Send downloads
to → Another DDM**) to send them there.

### Chrome, Edge, Brave, Opera and Vivaldi

Add it from the [Chrome Web Store](https://chromewebstore.google.com/detail/dannex-download-manager/plmckdlgphkcfkifahbkonbibfedckih): **Add to Chrome** installs it, and the browser keeps it up to date. DDM's **Add Dannex Download Manager to your browser** window opens that page in each browser it finds (**Add the extension** beside the browser). In Edge, first click **Allow extensions from other stores**; there the button is **Get**. Chrome and Edge may also offer it by themselves at their next start (**New extension added**): turn it on there. Nothing is added without your yes. To stop those offers, untick **Options → General → Test browser integration... → Let Chrome and Edge offer the extension by themselves**; a browser that added the extension from such an offer then takes it away again, while one you added from the store yourself stays. Uninstalling DDM takes the offers away too.

A browser you install later is offered the extension once, at DDM's next start, unless you chose **Don't ask again**.

If you can't use the store (a browser your workplace manages, or one with its store turned off), load the extension by hand. Its files are in the `extension` folder where DDM is installed: `%LOCALAPPDATA%\Programs\Dannex Download Manager\extension` if you installed it for yourself, or `Program Files\Dannex Download Manager\extension` if you installed it for everyone. Every release also has them as their own download, `...-extension-chromium.zip` (unzip it first).

1. Open the extensions page: `chrome://extensions`, `edge://extensions` or `brave://extensions`.
2. Turn on **Developer mode**.
3. Click **Load unpacked** and choose the `extension\chromium` folder.

**Dannex Download Manager** appears in the list. Leave it turned on. Pin its button to the toolbar to see at a glance whether the browser reaches DDM.

### Helium

In [Helium](https://helium.computer/), add it from the [Chrome Web Store](https://chromewebstore.google.com/detail/dannex-download-manager/plmckdlgphkcfkifahbkonbibfedckih) too: click **Add to Chrome**. Helium fetches extensions through its own services, so this works only while they're allowed. If Helium says **Extension downloads are disabled**, open `helium://settings/privacy/services` (**Settings → Privacy and security → Helium services**), turn on **Allow connecting to Helium services** and **Proxy extension downloads and updates**, and click **Add to Chrome** again. With those off, load the extension by hand, as above (`chrome://extensions` works in Helium too).

DDM's setup registers the helper where Helium looks for it, on Windows, Linux and macOS. On Linux and macOS DDM also offers the extension to Helium, through Helium's own services, so with them allowed it arrives by itself at Helium's next start (on macOS Helium asks first: **New extension added** in its menu, where you turn it on). The Linux packages (.deb, .rpm) leave that to the window below, writing nothing in your home folder. On Windows Helium can't be offered the extension this way: DDM's **Add Dannex Download Manager to your browser** window opens the store's page in Helium when Helium was installed with its setup; Helium from its zip isn't found there, so open the store's page in it yourself. Helium presents itself as Google Chrome, on purpose, so in **Options → General → Take downloads from these browsers** it is **Google Chrome**.

### Safari (macOS)

The Mac app carries the Safari extension: there is nothing to download. Safari 17 or later and macOS 14 or later are needed; on an older macOS, DDM doesn't list Safari.

1. Drag DDM to Applications and start it once. DDM's **Add Dannex Download Manager to your browser** window lists Safari: **How to Add** shows the steps below.
2. In Safari open **Settings → Extensions** and tick **Dannex Download Manager**. Click **Always Allow on Every Website**: the extension needs to read the site to pass your sign-in on.
3. While the app is not notarized by Apple (the experimental builds are not), Safari lists the extension only with unsigned extensions allowed: **Settings → Advanced** → **Show features for web developers**, then **Settings → Developer** → **Allow unsigned extensions**. Safari forgets that setting each time it quits.

Safari lets an extension neither see nor stop the browser's downloads, so what works differs from the other browsers:

- **Works as in the other browsers:** the right-click items, the button over videos, the toolbar button, **Alt**-click, DDM starting by itself, and every rule in Options.
- **A click on a link to a file type DDM takes** goes to DDM. A download the page starts by itself (a script, or a link with no file name in its address that the server answers with a file) stays with Safari: use right-click → **Download with DDM** for those.
- **Not available:** sharing the browser's proxy or VPN, and a download from a form.

### From the plain zip

The `-x64.zip` copy has no installer, but you can register the helper yourself. Open a command prompt in DDM's folder and run:

```
dannexdownloadmanager-nmhost.exe --register
```

This is for your Windows account only. `--unregister` undoes it. Then load the extension as above, from the zip's `extension` folder.

## What it takes

When you click a download, the extension checks DDM's Options:

- **Options → General → Take downloads from web browsers** must be on. Turn it off to send nothing to DDM.
- **Options → General → Take downloads from these browsers** must have your browser ticked.
- **Options → File types → Take these file types from the browsers** must list the file's type. The list starts with the usual ones: ZIP, RAR, 7Z, EXE, MSI, ISO, DMG, DEB, RPM, APPIMAGE, MP3, MP4, MKV, WEBM, PDF, AI models such as GGUF and SAFETENSORS, 3D files such as GLB and STL, and many more. Anything else can be added to the list.
- **Options → File types → Leave downloads from these sites to the browser** must not list the site. Names are separated by spaces, and `*` matches any part, as in `*.update.microsoft.com`. **Edit list ...** below it lists whole addresses to leave alone, one per line (`https://example.com/private/*`).
- **Options → File types → Don't take files smaller than** leaves small files (a receipt, an icon) to the browser. 0 takes any size.
- The extension must be allowed to read the site. When you limit it to some sites (or **On click**), it can't pass your sign-in on, so it leaves those sites' downloads to the browser.

![Options, General: Take downloads from web browsers and the list of browsers DDM takes downloads from](images/help/options-integration.webp)
*1 must be on, and 2 your browser ticked.*

When the browser keeps a download, the extension's status page (right-click its toolbar button → **Help**) says which of these left it there, with the file's name, and DDM's log has a line for each one (`logs\ddm.log` in [DDM's data folder](crash-reports.md#where-reports-are-kept)).

The address you clicked, the one its redirects led to and the page you clicked it on are all checked, so a site you excluded stays excluded even when its files come from another server. Everything else stays with the browser. Changes in Options reach the browser as soon as you save them (in Safari, within a minute); you don't need to restart it.

When DDM takes a download, it gets the browser's file name, size and type with it, so **Download File Info** shows them at once without asking the server again. A download from a form (a button that posts and gets a file back) is posted again by DDM with the form's data, once: when no answer comes DDM doesn't send the form a second time, since the site may have done what it asks for already (an order placed, an export made). A form that sends a file stays with the browser.

DDM asks for the file, or a player's stream, with what your browser's own request carried: the cookies exactly as it sent them (also those a site keeps only for a frame embedded in another site's page), the page's origin, the sign-in token a site's script adds to its requests, and the form a player posted. Your cookies and sign-in go only to the server the browser sent them to, never to another one a redirect leads to. The extension keeps them in the browser's memory for ten minutes at most, only for the tab's videos and downloads; they are never saved or written to a log, and they're forgotten when the tab closes.

When DDM takes a download, the browser's own copy is cancelled and removed from the browser's download list. In Firefox and the browsers built on it (Waterfox, Zen, LibreWolf), DDM takes it as soon as the server answers, before the browser asks *What should … do with this file?*: for a file DDM takes, that question never shows (Waterfox asks it for every new type of file). Files DDM doesn't take get the question as before. **Download File Info** opens in DDM (unless you turned it off in **Options → Downloads**). Cancelling there doesn't hand the download back to the browser.

<!-- steps -->

1. ![Download File Info in DDM for a file clicked in the browser](images/help/catch-file-info.webp)
   *Click a download link in the browser: Download File Info opens in DDM.*
2. ![The progress window of a download coming in over several connections](images/help/catch-progress.webp)
   *Start Download: the progress window shows it coming in.*
3. ![Download complete, with Open, Open with..., Open folder and Close](images/help/catch-complete.webp)
   *Download complete: Open the file, or Open folder.*

Downloads from a private window use that window's cookies, never the normal ones, and aren't kept in DDM's list after it closes.

Files DDM downloads from the browser are marked as coming from the internet, as the browser marks its own: Windows checks a program with SmartScreen before it runs and Office opens a document in Protected View.

## Files the browser would open

A PDF, a song or a video that the browser would show or play itself goes to DDM too, when its type is in **Options → File types** (not on the excluded sites): one you open from a link or the address bar, and one a page shows inside itself. To turn this off, untick **Also take files the browser would open** in **Options → General → Keys...**. This needs a Chromium browser (Chrome, Edge, Brave, Opera, Vivaldi) version 128 or later, or Firefox.

## The toolbar button

The extension does almost nothing you can see: everything else is set in DDM's own **Options**. A click on its button turns taking downloads off, and another click turns it back on. It is one switch for the whole browser: every tab, and the tabs you open later, go by it.

- **On**: the button is in colour, with no badge, as any button. Its tooltip says *Dannex Download Manager is on. Click to turn it off.*
- **Off**: the button is grey, with a small **X** in its corner and **OFF** on it. Every download stays with the browser until you click it again, and the **Download video** and **Download audio** buttons leave every page at once, open tabs included. (Right-click → **Download with DDM** and the keys that force a link still send that one link to DDM: you asked for it.)
- **DDM can't be reached**: the button is grey with a red **!**. A click opens the extension's status page instead of switching anything: in a sentence or two it says what is wrong and the one thing to do, offers DDM's download for your system when DDM isn't installed, and turns into **Dannex Download Manager is installed** by itself once DDM answers. See [The browser and DDM aren't connected](browser-help.md) for every case.

Point at the button: its tooltip says which of these it is, and what a click does.

Right-click the button for:

- **Download video from this page**: the video the tab plays, in DDM's **Download video** window, as the button over a player sends it. When the page's video or sound is copy-protected (DRM), nothing is sent, and the button shows an amber **!** for a few seconds; point at it to read why.
  On a playlist's own page this reads **Download this playlist**, on a channel's **Download this channel**: DDM opens with the whole list.
- **Download all links from this page**: every link of the tab, in DDM's Link grabber, as the page's right-click **Download all links** sends them. A page with no links shows a **–** on the button for a moment.
- **Download links from all open tabs**: the links of every web page open in the browser, in one list of DDM's Link grabber. The number on the button is how many tabs are left to read. See [Links from all open tabs](link-grabber.md#links-from-all-open-tabs).
- **Don't take downloads from this site**: adds the current site to DDM's excluded sites. A green **✓** shows on the button for a moment.
- **Help**: the status page: **Dannex Download Manager is installed** with its on/off switch (the same as the click), or what is wrong; and what else is worth knowing (the browser limiting the extension's site access, private windows, an update, the last download the browser kept and why). Its version is small at the bottom, beside **Help** and **Support DDM** (the maintainer's GitHub Sponsors page).

Chrome, Edge, Brave, Opera and Vivaldi add their own **Options** item to that menu; in Firefox it's **Manage Extension** → **Options**. The extension's options page holds only **Send downloads to Dannex Download Manager** (the same switch as the click) and, under **More**, the two things only the extension can do: **Download through this browser's VPN or proxy** (see below) and **Send downloads to**: this computer, or Dannex Download Manager on another computer. When DDM can't be reached, it says so there, with **See what to do** for the status page.

In Safari the toolbar button's click works the same way, but Safari gives an extension's button no right-click menu: open **Safari → Settings → Extensions → Dannex Download Manager → Settings** for the options page.

## A VPN or proxy extension

A VPN or proxy extension is a proxy for the browser only. Switch on **Download through this
browser's VPN or proxy** in the extension's options page, under **More** (right-click its toolbar
button → **Options**; it's off as installed), and
DDM downloads what it takes from the browser through the same proxy (with **Options → Proxy /
Socks → Use the browser's proxy for the downloads it hands over**, on by default; see
[Options](options.md#proxy--socks)). Switched off, the extension reads nothing of the browser's
proxy.

- **Firefox** asks you once, at the switch, to allow the extension to read the browser's proxy;
  switching it off takes that permission back. DDM gets the proxy the browser's own request for
  the file took, including the ones a VPN extension picks for each request.
- **Chrome, Edge, Brave, Opera and Vivaldi** can't ask for that permission at the switch, so the
  extension has it from the install (Chrome counts it under the access to every site the extension
  already asks for, so it adds no line to the install prompt and the update asks for nothing new).
  The switch asks nothing. DDM gets the browser's effective proxy, whoever set it (a VPN or proxy
  extension, a policy, the command line): a fixed server for the download's scheme (`http`,
  `https`, `socks4`, `socks5`), unless the address is on its bypass list, or its proxy auto-config
  script (by its address or inline). With no proxy, or the system's, nothing is sent and DDM goes
  by its own Options. A QUIC proxy can't be shared.

In both, the proxy's login is never read: a proxy that asks for the VPN extension's own login
can't be shared, and the download says so rather than going without it.

## Videos a page plays {#media-on-this-page}

Some pages play a video without a link to it, and some players hide it from the download button
too. The extension notes what the tab's players load (HLS and DASH streams, the way most sites play
long videos, and video and sound files, also those a player fetches piece by piece to play them
itself, as TikTok's does), so you can still save it:

- **The button over the video** lists the file its player played first, as a quality like the others, and
  sends the stream its player loaded ([below](#the-download-button-over-videos); see
  [Video downloads](video.md#from-the-download-video-button-in-your-browser)). In a feed, it sends
  the stream that video's player loaded, without opening its post.
- **Right-click the video → Download with DDM** sends the same, for a player with no address of its
  own.
- **Right-click the page → Download all videos and audio with DDM** opens, in Link grabber, the
  page's players and links to such files, and the files its players played without naming them:
  the page's main video first (below), then the others in the page's order, short clips last.
- In DDM, **Tasks → Download video from a page** takes the page's address.

**The main video.** A page often loads several videos: adverts, a trailer or a preview, and the
film you came for. The extension tells the main one apart the same way on every site, from what
it caught of each: the longest (its length as its player or its playlist says; a file whose length
isn't known counts by its size), with short clips (under a minute) and muted previews that loop
last. Where nothing ties a player to its own stream (its length, its picture), the toolbar
button's video item, **Download with DDM** on a player, and the button over a player that hasn't
said its length yet send the main stream, not the first one the page loaded (a pre-roll
advert's).

Start the video first: the extension notes what the page loads as it plays: whatever the browser
fetches as a video or a sound (by its type, or by its address's extension), and whatever a player
element plays even when its server names no type at all; a radio station's endless stream is noted
too, named after the station. A file a player fetches piece by piece counts as one file. On a page
that moves to another address without loading anew (YouTube, X, TikTok, SoundCloud), what its player
loaded stays: a post opened from a feed keeps the stream the feed's player loaded, tied to that
player by its picture's id or its length, never offered as the new page's own. A stream whose address
doesn't end in `.m3u8` or `.mpd`, served as plain text, is found too: when you press the button over
its player (or right-click it), the extension reads the first few kilobytes of what that player
fetched to recognise it. A file a player fetched piece by piece is offered only once its first
64 KB, read again from the page as the player read them, show that it is that player's whole video
(an MP4 of the same length and picture size; never a piece of a stream, which could be the picture
without its sound); **Download all videos and audio** leaves such files out. Nothing is read until
the video has played a second in view, or you point at the button or press it, and each file once.
Pieces of a stream (its segments) are never sent.

A stream's playlists are read in the frame of the player that loaded them, from what the browser
just got (its cache) first, and handed to DDM with the stream: a site that answers a playlist only
once, or only to its own page, still downloads. Requests a page's service worker makes for its
player count for that page's tab. A player in a frame with no address of its own (an inline frame,
`about:blank`, `blob:`) gets the button too. A page the browser prepares in the background before
you open it doesn't replace what the visible page's players loaded.

Copy-protected media (DRM: Widevine, PlayReady, FairPlay, as Netflix, Spotify and most paid
streaming and music services use) can't be saved: no tool may break that protection, and DDM
doesn't try. When the page's player decrypts what it plays (it was given the browser's decryption
keys, or met encrypted data), the button over that video or on that player's bar says **Protected**;
a click says that it can't be saved, and nothing is looked up or sent. The toolbar button's
**Download video from this page** says the same for that tab. A stream whose manifest says it is protected is never
sent as the video's stream, and a file read as encrypted is never offered nor listed by **Download all
videos and audio**: DDM looks the page up instead (a site may serve the same video unprotected another
way), and says so when all of it is protected.

To see players a page keeps out of the document, and whether one decrypts, the extension runs one
small script in each page's own world as it loads. It notes only those two things, for the button
over that page, and changes nothing the page does; nothing of it leaves the browser.

A song or video locked with a plain key (AES-128, as music sites lock their streams; not copy
protection) has its player ask the site for a 16-byte key. Many sites give that key to their own
player alone: only with a header the player's script adds, or once, just after the player read the
song's playlist. So a second small script in each page's own world keeps the 16-byte answers the
page's own requests get, in that page's memory (the last 32), and the extension notes which headers
the player sent with them. When you download that stream, the key that decrypts its first piece
goes to DDM with it, for that song alone (a player may ask for its key at another address than the
song's playlist names), and DDM asks the site with the player's headers only if it still needs to. Nothing else is
read, it all goes when the page does, and nothing leaves the browser unless you download that
stream. Safari's extension doesn't do this.

**What the page's own data names.** On Facebook, Instagram, TikTok, X, SoundCloud and Vimeo, a
post's video addresses are often in the answers the page gets from the site itself, not in anything
it plays yet. On those sites only (DDM gives the extension the list, and leaves out any where you
turned the button off), the extension reads a copy of those answers as the page gets them. It reads
only answers in JSON, up to 2 MB each, and the page gets its own unchanged and on time. The files
and streams they name stay in the browser's memory with the tab. When you click the button over a
post's video, they go to DDM with the click, beside its own lookup: the menu offers the post's
files at once, DDM reads the stream they name while it looks the post up, and **Download a
post** uses them when neither of its helpers finds the video. They're tied to the post you clicked
by its id in the post's address or in its picture, so another post of the feed isn't taken for it.
Nothing is sent before you click, and nothing is written to disk. Safari's extension doesn't do this.

**YouTube.** A watch page knows things DDM would otherwise have to guess: its visitor data,
whether you're signed in, the version of its player, and the tokens its requests carry. The
extension keeps these in memory for that tab and gives them to DDM only with a lookup of that
video. DDM passes them to its video helper privately, never on a command line or in a file. When
you're signed out, DDM first uses the page's own session in place of your cookies, then your
cookies with the tokens if that fails. DDM starts looking a watch page's video up as soon as its
player starts loading it, not only once you point at it. When YouTube offers a video only through
its own streaming protocol (SABR) and DDM can't download it, the menu and the **Download
video** window say that, not a general "couldn't read".

This needs nothing more from you: the extension already sees what the browser downloads in order
to hand downloads over. What it notes stays in the browser's memory and is forgotten when the tab
goes to another page or the browser closes.

## Right-click: Download with DDM

Right-click a link, a video, a sound or a picture and choose **Download with DDM**. DDM downloads it whatever its type: you asked for it, so the file types list and the excluded sites don't apply here (they only decide which downloads DDM takes over by itself). A video that plays as a stream goes to the **Download video** window with the stream its player loaded (HLS or DASH), as the [button over videos](#the-download-button-over-videos) sends it, with your cookies for the stream's server and the page as the referrer.

Select part of a page and right-click it for **Download selected links with DDM**, or right-click the page for **Download all links with DDM**: the links open in **[Link grabber](link-grabber.md)**, one list with each file's real name and size, where you tick the ones you want. While you send downloads to another DDM, the links open on a page of the extension's instead: tick the ones that DDM should download there and click **Download**. Right-click the page for **Download all images with DDM** (each picture at the largest size the page offers) or **Download all videos and audio with DDM** (the page's players and links to such files, and the files its players played): they open in Link grabber the same way. **Download links from all open tabs with DDM** does it for [every tab you have open](link-grabber.md#links-from-all-open-tabs).

If DDM can't be reached when you choose one of these, the help page opens at the section that explains why.

**Options → General → DDM's commands in the browsers' right-click menu → Edit...** chooses which of these six the browser's menu shows, and which sites' tabs the last one reads. A browser changes its menu when you next switch to it.

## The download button over videos

![The Download video button over a YouTube video in Chrome](images/help/video-button.webp)
*The button over a video. Drag it where you like; it stays there.*

Point at a video on a web page and a small **Download video** button appears at its edge. Click it and a menu opens over the video: DDM looks up the qualities it can download and lists them with their sizes. Pick one and it downloads at once, with only its progress window; DDM's main window stays where it is (with **Otherwise, add them to the queue without starting** on in Options, it goes in the queue instead). **Open in DDM...** at the bottom of the menu opens the **Download video from a page** window instead. DDM must be running for the menu: when it isn't, or for another DDM you send downloads to, a click opens that window directly. It takes the video you clicked: its own file when it plays one, or the stream the player loaded (HLS or DASH), else the page. When the button can't tell which one you mean, open the video's own page and use the button there, or paste that page's address in DDM's **Tasks → Download video from a page**. Embedded players work too, and your sign-in for the site, the page that embeds the player and your browser's User-Agent go with it, so videos for members, or that play only on the site that embeds them, can be downloaded. Sound players get the button too.

It stays out of the way: it shows while you point at a video (or the player has the keyboard's focus; **Tab** then moves to the button), fades when the pointer rests, and leaves out small videos and short muted loops (animated pictures, backgrounds). It's ready from the moment the page starts, without waiting for the rest of it to load; once a player is seen loading a stream, that frame's largest video gets it from 128 × 72 pixels. A video that starts playing with at least half of it in view (a feed's video playing by itself, a page's own player) gets it too, half transparent, until you point at it; it goes once that video stops or leaves the view, and the next one playing takes it. The video you point at keeps it. In fullscreen it follows the video when the player allows it. On copy-protected media (DRM) it says **Protected**, and its click says that it can't be saved.

- **Move it**: drag it anywhere along the video's edge; it snaps to the nearest edge and stays there on that site.
- **Its menu** (the arrow next to it): **Hide on this video**, **Never on** the site (DDM remembers the site, without its `www.`, so its other addresses such as `m.` are covered too), and **Button settings...**, which opens DDM's Options (when DDM can't be reached, the button says so).
- **Its settings**: **Options → General → DDM's download button over videos in browsers → Edit...**: turn it off; show it **Over videos**, **Over sound players**, or both; leave it off media shorter than so many seconds (the browser knows a video's length once its player has loaded it, and shows the button until then); choose **Where it shows first** (top right unless you choose another corner; dragged elsewhere on a site, it stays there on that site); pick its **Button size** (small, normal or large) and **Button look** (like the system, which goes dark when Windows is dark, light or dark; its menus follow); and see or edit the sites it never shows on. **Never on** in the button's menu adds to that list, and a site added there while Options is open is kept when you click OK.

![The Download panels settings: the button on or off, and the sites it never shows on](images/help/download-panels.webp)
*Options → General → Edit...: what the button shows over, from what length, where, and the sites it never shows on.*

### Whole playlists and channels

A video you play from a YouTube playlist has the button in two halves: **This video**, and **Whole playlist (6)** with the playlist's length. The second opens DDM's window with every video of the playlist, to choose one quality and the subtitles for all ([Playlists and channels](video.md#playlists-and-channels)). On the playlist's own page, where there is no player to point at, a button of its own stands in the page's corner: **Download this playlist (6 videos)**. Its **X** takes it away until you open the page again.

A link to a playlist or a channel, right-clicked for **Download with DDM**, opens the same window.

The button follows the rest of the integration: it doesn't show when **Take downloads from web browsers** is off or the browser is unticked.

### Music, podcasts and radio

Music sites, podcast pages and radio stations play their sound from a player you can't point at:
hidden behind controls of the page's own, often a bar along the bottom of the window (YouTube Music,
SoundCloud, Boomplay, a radio's player). When such a sound starts playing (or the tab starts making
sound and its page loaded something to offer), a **Download audio** button stands on that bar, at its
end, half transparent while the sound plays; over a podcast's own player box when the page has one,
else at the window's bottom corner. It acts like the button over a video: its menu lists the file
the page plays first (an MP3, a radio station's broadcast), as a quality like the others, then DDM's own lookup of
the track, and opens on its **Audio** tab (on YouTube Music too, whose songs DDM looks up with
its video helper). The file is named after what the page's player tells the system it plays (the title and
artist your media keys and lock screen show), else the song and artist the player bar shows (on
any page of the site: never a song of its queue), else the station's or the page's name. The ✕ hides it
for that track; unticking **Over sound players** in the button's settings (**Options → General →
DDM's download button over videos in browsers → Edit...**) turns it off with the button over sound
players.

## Keys to force or prevent capture

Hold **Alt** while clicking a link to let the browser download it instead of DDM. The link is followed as a plain click follows it, so a site that checks your browser first can do so, and the file it leads to stays in the browser.

Hold **Ctrl+Alt** while clicking a link to have DDM download it whatever its type, as **Download with DDM** in the right-click menu does: a page, a picture, a file type Options leave to the browser. Neither the page nor the browser does anything else with that click (no tab opens).

Both count for a download that a button, a form or a page's script starts, as for a link: hold **Alt** as you press the button and the browser keeps what it downloads; hold **Ctrl+Alt** and DDM takes it whatever its type. Keys held down while such a download begins count the same.

Hold the keys you choose to **take the file a click leads to** (none as installed) while clicking a link, and DDM downloads the first file that click leads to, whatever its type, and only that file. The click goes on as an ordinary one, in the same tab: a file host's waiting page loads, counts down and sends you on, and the file it ends with is DDM's. The page itself, its pictures, its scripts and anything else it loads meanwhile never are, and the next file you download goes by Options again. A file the browser would show (a PDF, a video) counts too. It waits two minutes for the file at most.

All three are set in **Options → General → Keys...**, and on the extension's own options page (**Keys held while clicking a link**), which change the same setting: each can be **None**, Alt, Ctrl, Shift, or two or three of them together, and they must differ (on the extension's page, a key chosen for one list leaves the others). They count exactly as held: with Alt chosen, an Alt+Shift click is an ordinary one. Ctrl+Alt is the default for forcing because nobody makes that click for anything else: a browser opens a tab for Ctrl, a window for Shift and downloads for Alt, and on Windows Alt+Shift switches the keyboard layout. A key chosen to leave links to the browser keeps the browser's own meaning (Shift still opens a new window, which downloads the link); a key chosen to force a link replaces it. On a Mac, Ctrl in Options is the Command key (⌘), since a Control-click opens the right-click menu there: Command+Option forces a link. A change reaches the browser as soon as you save it (in Safari, once you switch back to it). The **Keys...** window also holds **Also take files the browser would open**.

To keep a site's downloads in the browser for good, right-click the toolbar button → **Don't take downloads from this site**, or add the site to **Leave downloads from these sites to the browser**. To keep a file type in the browser, take it off the file types list.

## A site that lets only browsers through

Some sites' bot checks (Cloudflare's challenge, Akamai's edge) let only a browser through, even after DDM asked once more the way your browser connects. DDM then says *this site lets only browsers through* and offers **Download with the browser**: a button in the download's progress window, and an item in its right-click menu in the list. It's still there after DDM restarts.

It opens the download's address in the browser the download came from, or in your default browser when DDM doesn't know which one it was (a link you added in DDM yourself) or doesn't find it (on Linux, a Flatpak or Snap browser). Answer the site's check there if it asks for one. When the browser starts the download, its extension offers it to DDM as usual, and DDM leaves it to the browser: the browser keeps it, and the extension's status page (right-click its toolbar button → **Help**) says why. DDM does this once for that address (or the one its redirects led to), within 10 minutes of your click; after that, the link's downloads come to DDM again. DDM's log notes each one.

The download's row stays in DDM's list as it was, and **Resume** tries again from DDM. Where DDM shows no such button (a link the Link grabber or **Download File Info** looked at before adding it), hold **Alt** as you click the link to leave that download to the browser ([Keys to force or prevent capture](#keys-to-force-or-prevent-capture)).

## When DDM isn't running

You don't need to start DDM first. When the browser hands over a download and DDM isn't running, the helper starts it and passes the download on.

If DDM can't be reached at all (it was uninstalled, or the helper isn't registered), the download stays with the browser, so nothing is lost, and the toolbar button turns grey with a red **!**: a click on it opens the extension's status page, which says what to do. See [The browser and DDM aren't connected](browser-help.md), or run **Options → General → Test browser integration...**.

![Options, General with Test browser integration...](images/help/test-integration.webp)
*Test browser integration... says which browsers have the extension, and which are connected now.*

## Next steps

- [Tutorial: catch downloads from your browser →](guide-catch-browser-downloads.md)
- [Change which file types DDM takes →](options.md)
- [If the browser doesn't hand downloads over →](troubleshooting.md)
