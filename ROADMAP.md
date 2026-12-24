# Roadmap

What's done, what's being built and what's planned for Dannex Download Manager. Released
changes are in [CHANGELOG.md](CHANGELOG.md). Ideas and bug reports are welcome in
[Issues](https://github.com/Riskraptor/dannexdownloadmanager/issues).

✅ done · 🔄 being built · 📋 planned · 🔍 looking into it

## Next version

### Looking into it

- 🔍 Firefox containers: refreshing an expired download address asks the default container's
  sign-in, not the download's own
- 🔍 The video button on Firefox for Android (it stays hidden there; a page's video could go to
  Dannex for Android too)

## Dannex 2.5.0

### Done

- ✅ Movies: a page of films free to watch, played at once, and the picture and story of any other
  (from TMDB); Continue watching, with films that clear themselves away; Watch later
- ✅ Add torrent: a film's or a series' picture, year, rating and story beside its files, and its
  episodes' names
- ✅ Watch now opens only the player, and plays a torrent already in the list; Save keeps what is
  watched
- ✅ Torrents: a name chosen while adding, several with one answer, a file before the others, each
  torrent's own sharing and trackers, a watched folder, files left unticked by their names,
  encryption, a newer engine; Delete with its files for finished torrents and galleries
- ✅ Search: saved searches that tell of new torrents; a torrent's hash alone taken as its magnet
- ✅ The Dannex Player: changing the sound or the subtitles while streaming no longer stops it,
  every wait shown with its reason, the next episode, pictures along the bar, subtitle looks, a
  small window on top, a sleep timer, a page of its keys
- ✅ Play while downloading: a video or a song from the web plays before it is whole, the part
  being watched brought first
- ✅ One download over several networks at once (cable, Wi-Fi, a phone):
  [#12](https://github.com/Riskraptor/dannexdownloadmanager/issues/12)
- ✅ Whole playlists and channels with the subtitles chosen, translated ones too
- ✅ The links of all the browser's open tabs in one list to tick, of every site or those you name
- ✅ Setting up the browsers' extension shown step by step, and checking for updates with a bar
  that moves
- ✅ DDM's window never held up by a drive, a phone or a list of thousands; the chosen network
  adapter kept to by everything DDM sends
- ✅ Dannex for Android: its own browser, videos looked up on the phone itself, queues, and
  downloads that go on when the phone's battery saver or a change of network would stop them
- ✅ Videos: more kinds of picture and sound to choose from, chapters, covers, subtitles alone, and
  live recordings that survive a stop, a crash or a lost connection
- ✅ "Why doesn't it connect?" finds what keeps a download from its server and offers the button that
  mends it; a server that is down is waited for; sites with settings of their own
- ✅ A link that ran out is looked for again on its page by itself; WeTransfer links, short ones too,
  download the file behind their page
- ✅ Deleted files go to the Recycle Bin; a stopped download can be moved, or go on at another
  computer; missing files taken off the list; free space shown and counted for downloads together
- ✅ Archives: their passwords remembered, single files out of a ZIP, finished ones tested and a
  ZIP's damaged part downloaded again
- ✅ A copy of the list kept each day, and brought back when the list can't be read
- ✅ DDM draws another way and goes on when the graphics driver stops
- ✅ The list: a details pane, new columns, downloads dragged onto queues and out of the window; a
  small window with the running downloads; DDM's windows wait while you watch, play or present
- ✅ Settings saved to a file and taken back, with the passwords locked or left out

## Dannex 2.4.5

### Done

- ✅ The button over videos stays on the video on pages whose own style zooms or transforms the
  whole page (it showed beside the video, or half past an embedded player's edge)
- ✅ Songs whose key the site gives its own player alone (Boomplay's, asked at another address
  than the song's list names): the key the player got, checked on the song's first piece, goes to
  DDM with the song, for that song only; DDM asks as the player did, after reading the song's list
  again, and before any of its pieces (no more "Connecting..." then "The stream's key was refused
  to DDM")
- ✅ A song playing in a site's player bar is named by the song shown in the bar, on any page of
  the site (Boomplay's bar also holds its whole play queue, hidden: never taken for the song)
- ✅ The Dannex Player: a song's own view (its tile or cover, title, artist, moving bars), a
  video's title at the top in a window too, Windows' own typeface, and a Settings menu (repeat the
  file or the list, shuffle, the picture's shape, save a picture); Add files... opens its picker
  above the player
- ✅ Firefox for Android hands downloads to Dannex for Android on the same phone (a switch on the
  extension's pages; the app asks before each one)
- ✅ A finished download, a phone's upload or an eD2K file never replaces a file that appeared
  under its name meanwhile; a download read by LAN Boost or a phone no longer fails at 100%
- ✅ FTP: a transfer cut short is never taken for the whole file when the server says no size
- ✅ Streams: a refused key keeps the pieces, a busy playlist is asked again, Stop stops at once
  while the list is asked again, a piece that keeps breaking ends the download after a while
- ✅ Download File Info and Download complete no longer redraw their icons every frame (the
  "Missing texture" floods in the log)
- ✅ The extension: a private window's or container's download never carries another's sign-in;
  the take-the-click keys survive until the file comes; a private download sent to another DDM
  stays private; pages that check for news often are read once per answer
- ✅ aria2 programs choose folders only inside the download folders

## Dannex 2.4.4

### Done

- ✅ The window no longer waits for Windows to start a thread (#11): the threads it asks for are
  started by a thread of their own
- ✅ Freeze reports read from a snapshot taken while the window still didn't answer, when the
  freeze's own came after it answered again (#14); a report cut to fit GitHub's form keeps the
  newest lines of DDM's log
- ✅ **Downloads from WeTransfer no longer stop near the end** (#13): its download links work
  for 10 minutes; a download still running then stopped with 403 when a connection asked for a
  part anew. A download whose link stops taking requests part-way now finishes from the parts
  already on their way
- ✅ Torrent videos start sooner (on a test swarm: first bytes in 2.5 s instead of 4.2, the
  video's end in 4.1 s instead of 12.7): the piece a player waits for from up to three peers at
  once, a video's end (its index) right after its first piece, slow peers leaving the next pieces
  to faster ones, short request queues while a video plays, a waiting player's pieces first
- ✅ Torrent peers that failed tried again after 2 s instead of 10
- ✅ A magnet link's file list from a torrent cache website alongside the peers, in about a
  second: a switch in Torrent settings, off by default; only the torrent the link names (its
  fingerprint checked), over HTTPS, the link's own trackers kept
- ✅ Torrents a debrid service already has start at once: TorBox, Premiumize and AllDebrid are
  asked first (3 seconds at most, then peers as before; Real-Debrid can't be asked), on by default
  in Options → Accounts; such a torrent plays while it downloads from the service's own link, with
  skipping, or from the disk as it comes when the link can't skip

## Dannex 2.4.3

### Done

- ✅ The main video of a page that loads several (adverts, a trailer, the film) told apart on
  every site: the longest (by its size where its length isn't known), short clips last. First in
  Download all videos and audio's list, and the stream the toolbar's video item, the right-click
  menu on a player and the button over one that hasn't said its length send

## Dannex 2.4.2

### Done

- ✅ Torrents left to another app with two switches in Torrent settings: the browser's `.torrent`
  files and copied magnet links (`TORRENT` in File types), and what opens them
- ✅ Torrent settings' open-with switch shows ticked when the setup made DDM open them, so
  unticking it gives them back

## Dannex 2.4.1

### Done

- ✅ The video tools inside the Windows setup and zips: every quality, with sound, from the first
  click, offline too
- ✅ No GitHub API for updates of DDM, its video tools, the Dannex Player or the Android app
  (its hourly limit is shared by everyone behind one address)
- ✅ The browser's quality menu opens Download video, which says it is getting ready, while the
  tool that joins picture and sound is still coming
- ✅ Smaller updates: Update now keeps the video tools a copy already has

## Dannex 2.4.0

### Done

- ✅ No false speed while a torrent checks the files already on the disk
- ✅ Internet Archive torrents from a plain magnet link (hash and name only): the Archive's web
  seed and trackers, and its file list from the Archive alongside the peers, in seconds; a web
  seed's changed file no longer asked for again and again; a torrent's Transfer rate is the
  bytes arriving
- ✅ Web seeds back within a minute of working again (2 s after a broken request among good
  ones), and why one failed in the log
- ✅ uTP lives through a gone peer on Windows (it stopped for the whole session)
- ✅ The phone's player turns with the phone (its auto-rotate and rotation lock), never by
  itself; Rotate holds a turn and a second tap lets it go; Wide videos open in landscape is a
  setting, off
- ✅ Torrent search from the phone fast and steady: a newer search drops the one under way on
  both sides, the computer answers each phone's searches one at a time and the newest first, a
  search is answered or given up within 10 seconds and asked again for 20 at most, then "doesn't
  answer" with Try again, pages compressed to a quarter; measured hop by hop against a million
  torrents (`crates/remote/tests/search_speed.rs`)
- ✅ The phone reaches the computer by the best path: the computer says where it is found
  (`GET /api/reach`: relay, direct and home addresses), the phone's tunnel dials the whole address
  (direct from the first packet, no address lookup needed) and at home tries the computer's new
  addresses and looks for it while on the relay
- ✅ Your own cookies for a site (Options → Sites Logins): a `cookies.txt` file or a pasted
  Cookie header, kept like the passwords, sent only where they belong, for downloads, video
  downloads and refreshing an address
- ✅ The browser extension on Firefox for Android points to Dannex for Android instead of
  offering a download for a computer
- ✅ The download button's quality menu instant: the qualities the page's player knows the moment
  it opens, DDM's own taking their place; a click on one opens Download File Info at once, which
  fills in as DDM finds the video; one look-up shared by pointing, opening and clicking
- ✅ The menu's rows read like a file: the video's title, then "MP4 file, quality 1080p", "M4A
  file, original audio", "MP3 file, 320 kbps"
- ✅ Videos found in the browser named after their real title on any site, never a bare number,
  "videoplayback" or "(3) Facebook"; an embedded player's video after the page it is on
- ✅ Streams the browser's own player plays, at addresses with no `.m3u8` served as plain files,
  caught and downloaded as streams (they were offered as a **TS** file that never finished)
- ✅ An address that answers with a video stream's playlist, added as a file, downloaded as the
  video
- ✅ A stream with no qualities to choose from offered as TS and as MP4 (the same pieces, nothing
  encoded again), named after the page's title with the video's length
- ✅ Download all in the menu of DDM's button, on a page that played several videos
- ✅ The button reads streams from servers that let any site read them (their length, their
  qualities), and gives each of a page's players its own stream
- ✅ Every kind of web player checked on DDM's own test server in Chrome, Brave and Firefox, an
  automated test ([Players checked](docs/players-checked.md))
- ✅ A post shared from the phone found fast: share links followed to the post in a second
  (Facebook's and Instagram's), its photos and videos looked for together and added as each is
  found, the phone shown the first at once; a post only people signed in see says so
- ✅ A video or post shared from the phone named after its own words (Facebook's counts and page
  name off), else who posted it and the day, never its number; a post's photos numbered "-1", "-2"
- ✅ The Phones page redone: headings with counts, one row per file in even columns, the paired
  phones in a card, empty parts that say how to fill them
- ✅ Videos start at once: DDM chooses the formats from the page it read (no helper run between
  the pick and the first bytes), joins a picture and its sound itself, checks the media servers
  beside the download, and leaves a server that sends nothing for another the site lists
- ✅ No video stuck on "Connecting...": a server that sends nothing is left within 2 s for another
  that answers (8 s midway, keeping what came), then a fresh address; a gone network is waited for
- ✅ Every quality of the video menu downloads, falling back to the nearest one below when the
  servers this computer reaches don't offer it
- ✅ Torrent search, faster and clearer: number boxes take every key (a full one ignored the
  next), the settings page as four cards with counts written your language's way, a speed limit
  up to 8 MB/s, the status line's speed labelled, a search never waiting for an older one or for
  the index's counting, lookups that go past silent nodes (more torrents an hour for the same
  traffic), and the phone app's loading look while results come (its comet as DDM's turning
  ring)
- ✅ Torrent search at a million torrents, for the phone too: the first letters typed answer in
  about 9 ms (220 to 290 ms before), searches from the phone and from DDM run side by side, the
  phone's next pages come from the first page's results, and its searches no longer wait for
  DDM's hidden window
- ✅ The Library no longer waits minutes on a computer short of memory: only its reads at low
  priority, within 20 s a pass (the rest at the next), the player's memory shared instead of
  copied for each update, a slow pass's steps in the log; thumbnails wait while memory is short
- ✅ Freeze and crash reports say first, in plain words, when the computer was out of memory,
  with the memory at that moment; DDM stopped at once by Windows gets its report window; DDM
  carries on where a task couldn't get a thread, its work beside the window on a thread it keeps
- ✅ Dannex for Android's Settings rebuilt: a search over every setting, eleven groups showing
  their current values, rare settings under Advanced, export and import, reset with Undo, a
  report for support with personal details taken out; 2.3's settings carried over
- ✅ Saving on the phone end to end: Download/Dannex, the phone's folders by kind or a folder per
  kind; a taken name asked about, numbered, replaced or skipped; a full phone said plainly and
  waited out; Wi-Fi only, roaming, the charger, the schedule's days, a lower limit in set hours
  and retries each a setting, the list saying which holds a download; files from computers
  saved at once or waiting for Save; a finished file moved to another folder
- ✅ Torrents, the player, notifications and the look on the phone set in Settings: limits,
  seeding rules, port, encryption and DHT; starting speed, skip length, subtitles and languages;
  notifications by kind; accents, compact rows, motion and the app's language
- ✅ The phone's touch: swipe a download to pause or resume it, or off the list with Undo; pull
  down on Computers or the Player tab to ask again; ticks under the finger; 48 dp targets for
  the filters; a predictive back gesture

## Dannex 2.3.0

### Done

- ✅ **No freeze on older Intel graphics as a window opens** (#10): a window made hidden no
  longer waits for the screen when it's drawn.
- ✅ Save part of a video: From / To under the qualities in Download video (and `video-get
  --section`), cut at the keyframes or exactly, the file name marked with the part
- ✅ Live broadcasts recorded from their start or from now, the progress window showing how long;
  Stop keeps what was recorded as a file that plays
- ✅ Programs made for aria2 (AriaNg, browser add-ons) send downloads to DDM and see its list over
  aria2's JSON-RPC, off by default (Options → Remote → aria2 programs...)
- ✅ Streams locked with a key (Boomplay's songs and other music sites): the key asked for as the
  page asks and handed to DDM, each request with the cookies the browser keeps for its own site,
  songs named by their own title, progress honest to the end; a public list of the sites checked
  (docs/sites-checked.md)
- ✅ One link to a social site's post saves every photo and video in it (Facebook, Instagram, X,
  TikTok, Reddit, Pinterest, Tumblr, Bluesky): Download a post lists several, one goes to the
  usual window; from Add URL, the browser, the command line and a phone's share alike
- ✅ A post shared from the phone says what came of it there: found and downloading (how many
  photos and videos), or nothing to save and why in plain words, with Try again and Open post, in
  the share sheet or a notification (needs DDM 2.3 on the computer)
- ✅ Streams whose key a site refuses are downloaded another way after one fresh try, said once in the log;
  "Finishing..." while a video is joined or made an MP3, not a stuck 99.90%
- ✅ Dannex Player's controls all answer a click (only the sliders did); a playlist
  panel (play, reorder, remove, add files), Speed, Subtitles and Sound track menus, its own
  seek and volume notes instead of the player's floating bar; each control tested end to end
- ✅ Torrent search at millions: a DHT node that answers as a client's does and hears what
  passes, more while the line is idle; under 400 bytes a torrent, a million searched in
  milliseconds; states that say what to do (Turn on, Look for more, what to try), details with
  quality and languages and the files as a tree; your own Torznab indexer and the Internet
  Archive if you like; the phone says which computer it searches and can ask it to turn search on
- ✅ Redownload replaces the finished file under the same name, as in IDM (not "name (1)"), once
  the new copy is complete; a redownload that fails or is stopped keeps the old file
- ✅ The phone app's new look, DDM's own (the Comet's night sky, a download's progress as a
  comet): the Now panel, computers that say where they stand and the fix, sending as one flow
  (away first, then each file's stops: waiting, sending, delivered, saved), shared files ticked,
  a first start that offers pairing and keeps it waiting if skipped
- ✅ The website for 2.3 and the phone: the lab's running time against IDM beside Download, what's
  new on the home page, every lab test on its board, an Android page with the real phone screens
  and an Android door in the menu, a page for the Library and Dannex Player, Add to Firefox beside
  Add to Chrome, and answers on speed, the phone app and Redownload
- ✅ Files between the phone and the computer as one flow that never looks stuck: each moment
  named in a window like a download's (waiting, receiving with speed, time left and the path,
  stalled with why and what to do, checking, saved); a Phones node with what comes, what goes
  (waiting, sending, delivered, saved on the phone, cancellable) and what each phone sent (Send
  back); asked before sending to a phone that is away; checksums checked, folders as folders,
  asked before a very large file, a folder per phone
- ✅ The phone app's side of that flow: "Waiting for Studio PC to say yes" (going the moment they
  do, "said no" with the file kept on the phone), every file's SHA-256 sent and a damaged one
  sent again once, folders sent as folders and several files as one batch ("3 of 12" on both)
- ✅ Download dialogs compared with IDM's side by side: Download File Info's Preview lists a ZIP's
  files before it downloads; Duplicate download link shows the address in a box, which download it
  is, and remembers a choice; Download complete keeps the file's name in sight and has Alt keys
- ✅ Every download link clicked opens its own Download File Info, as IDM's do (a second one no
  longer waits unseen behind the first); a queue's downloads finish without a Download complete
  box each, as IDM's
- ✅ Faster checks of every change: all the tests at once, each in its own process; only the
  checks a change needs, on GitHub and on a contributor's computer (`tools/dev/check.ps1`); kept
  builds of the libraries that GitHub no longer throws away
- ✅ Every option works end to end: each setting followed from where it is changed to what reads
  it, through a restart and to the browser extension; `/p` holds with Download File Info, a proxy
  configuration script and the debrid services' host lists are asked for again until they come,
  and a server run keeps its own choices out of Options; `/f` keeps its name and the size is still
  looked up, the command line's downloads go through Options' proxy, DNS, adapter and
  User-Agent, and the automation API and the relay server have their controls in Options →
  Remote
- ✅ Every wait on the phone drawn: the shape of what is coming while a search, a result, a
  torrent, the Player tab or a list loads (never flashed when it comes quickly); the comet round
  the computer while pairing (its steps on a line) and while search asks a computer again; a ring
  from a computer's dot while it is reached; the player's start; Android's "Remove animations"
  respected and nothing moving off screen
- ✅ eD2k links downloaded as any address (Add URL, the clipboard, the command line), each part
  checked, resumed where it stopped, the queue place shown; Options → eD2k for the servers, the
  port and sharing; DDM opening eD2k links when asked
- ✅ Every action in the app measured, from the click to what it shows (windows, a new download's
  row, the browser's questions, the Library with 5,000 files, torrent search, the start), and the
  slow ones made faster: the Library reads thousands of files at once, the language window no
  longer waits for every script's font, the Link grabber opens twice as fast with thousands of
  links, torrent search asks as you type, the list is saved off the window; the numbers are in
  `docs/dev/instant.md`
- ✅ Loading that shows what's coming: the shape of the results, files and tiles while they come
  (a video's or a post's look-up, torrent search and its details, a torrent's files, the Library
  and its thumbnails, the player starting, other languages' names), moving bars where the time is
  known (pairing codes, sending to a phone), one calm motion that Windows' "Animation effects"
  turns off
- ✅ Faster from busy servers: one that turns a request away now and then keeps all its
  connections; small files started a while after Download file info's look get all their
  connections; how IDM downloads,
  seen from the server, beside DDM's speed in the same hour
  ([docs/bench/idm-behaviour.md](docs/bench/idm-behaviour.md),
  [docs/bench/speed-2026-12-05.md](docs/bench/speed-2026-12-05.md))
- ✅ The browser extension catches more, sooner: what the browser's own request carried (its
  cookies as sent, a site's token, the page's origin, a player's posted form) goes with the stream
  or the file; playlists read again in the player's own frame, so one a site answers once still
  downloads; a service worker's requests counted for their tab; players in inline and `blob:`
  frames; the button shown from the page's start; Alt and Ctrl+Alt for a button's or a script's
  download; a page prepared in the background no longer replaces the visible page's streams
- ✅ The browser talks to DDM over one open line: the button over videos and downloads answer
  faster, a change in Options reaches open pages at once, and Refresh download address tries the
  link again with the browser's cookies for it now, for a sign-in that ran out mid-download
- ✅ Everything says DDM: no window, download log, error, help page, website page or command-line
  message names the programs DDM uses behind the scenes; Helpers lists them by what they do, and
  their own messages come in DDM's words
- ✅ Social posts and YouTube from what the page itself knows: on Facebook, Instagram, TikTok, X,
  SoundCloud and Vimeo the extension reads the site's own answers to the page and hands the post's
  files and streams to DDM with the click (the menu at once, DDM's own reading beside its look-up,
  Download a post); a YouTube watch page's session, player version and tokens go with DDM's
  look-up, the
  lookup starts with the player, and a video offered only through SABR is said so

## Dannex 2.2.0

### Done

- ✅ LAN Boost over a network cable plugged straight between two computers, used first while it
  answers; the Pair window lists a computer once
- ✅ Torrents between your paired computers: a torrent you add asks your other DDMs whether they
  share it and takes them as its first peers, whatever the router does with local discovery
- ✅ File names: a link without a name gets its file type's extension; a page's title loses the
  site's name and words like "Search:" or "MP3 Download", and becomes "Artist - Title"
- ✅ YouTube subtitles chosen per video, never the site's machine translations, so no video waits
  for them
- ✅ Several subtitle languages at once in Download video, the uploader's and automatic ones
  together
- ✅ A video's file before its HLS stream: on YouTube, full speed over several connections and a
  third of the size of its 1080p "Premium" stream
- ✅ Dannex Player: its own controls, a seek bar that shows what has come, each button named on
  hover; a torrent's start says how many peers it waits for
- ✅ Dannex Player for any video or music on the computer: Open with, the default player (Windows'
  Default apps, Linux at once), Tasks → Play a file, the rest of the folder after it
- ✅ The browser extension's toolbar button: one click turns DDM off or on again, with no panel
  in between; this page's video and all its links are on the button's right-click menu
- ✅ The extension on Firefox Add-ons (addons.mozilla.org): Add to Firefox installs it for good, and
  Firefox keeps it updated; DDM's window for adding the extension opens its page
- ✅ Dannex for Android's card: once after the update, in the main window's corner, a QR code
  that installs the phone app and Pair a phone...; Help → Dannex for Android... shows it again
- ✅ Unfinished downloads wait in DDM's own temporary folder, as in IDM: your folders show only
  finished files, finishing is a rename (a hidden `.ddm` folder on another drive), and a file
  copied from a temporary folder on another drive is checked before it takes its name
- ✅ Downloads that never give up on the network: after an hour without it they keep trying every
  two minutes, and go on at once when it is back; connections that gave up in a blip, or that a
  busy server turned away, are opened again
- ✅ Why is it slow? names a slow DNS server, a proxy and the Wi-Fi itself, each with its fix
- ✅ DDM's windows stay with DDM: questions and Download complete no longer float above other
  programs, and progress windows come back with the main window
- ✅ Add torrent shows long names: a wider window, a Name column you can widen (double-click fits
  it), names cut in their middle and whole on hover, the selected file's whole path under the list,
  and whether what you ticked fits on the drive; torrents of tens of thousands of files open and
  scroll at once, in Add torrent, the Files tab and the Torrent files window
- ✅ Opening torrents with DDM only when you choose it: Torrent settings says which program opens
  .torrent files and magnet links now, and Make DDM the default asks the system (Windows' Default
  apps, Linux's desktop); DDM never takes them back from another client at its start, and the
  Windows setup leaves its box unticked when another client has them
- ✅ Torrents speak uTP besides TCP; a magnet link's own peers, web seeds and selected files are
  used; the Trackers tab shows each tracker's seeds, peers and finished downloads; the Peers tab
  shows each peer's country, speeds and connection; private torrents say so; a BitTorrent v2-only
  torrent says why it can't be downloaded
- ✅ Torrent search: torrents DDM finds on the BitTorrent DHT, kept and searched on your computer,
  results as you type with filters and details, Add torrent or Watch now in one click; off until
  you turn it on, within the speed and disk room you set, waiting on metered connections
- ✅ Finding your other DDMs and phones on the network at once: DDM says where it is by its name
  (mDNS, `_ddm._tcp`, no Bonjour needed), on every adapter and over IPv6 too, follows a changed
  address, and asks your paired DDMs directly when the router drops the rest; it looks again
  after sleep and when a cable is plugged in
- ✅ Pairing two DDMs from one computer: the other one asks with the code, one click there; each
  paired device says how it is connected (the cable, Wi-Fi) or why not, with the fix (Windows
  Defender Firewall's private and public networks)
- ✅ The phone app plays your downloads from the computer, a finished file or one still
  downloading, seeking anywhere (`/api/file`)
- ✅ Reach your computer from anywhere: a paired phone reaches DDM on mobile data or any other
  network, behind any router, with nothing to set up (directly when it can, else through a relay
  that only passes encrypted data along); Options → Remote → Files and reach
- ✅ Files both ways between the phone and the computer: the phone sends files that land in the
  download folder (or a folder you pick, or asked each time, or that phone's own), resumed after a
  drop; the computer sends files and links to a phone, which gets them when it comes back; each
  send's state shown, sent again in one click; the phone hears everything as it happens
- ✅ Videos a page's player streams (HLS, DASH): DDM reads the stream itself and downloads it
  directly; the button's menu has its qualities at once, and says when a picture and its
  sound are joined
- ✅ Streams that never give up: the network waited for, pieces named or served as pictures taken
  by what they hold, a resume that goes on with the stream it had, a page that's gone said
  plainly with every piece kept for Refresh download address; every failure in plain words
- ✅ Keys that take only the file a click leads to (a file host's button), set in Options or on the
  extension's options page
- ✅ Refresh download address, as IDM and more: DDM first looks on the page the download came from
  by itself; else the page opens in its browser and the download waits ("Waiting for a new
  address"), and the link you click there (or copy, or give Add URL or your phone) takes its place
  and it goes on, with no second download; offered right on an expired link's error
- ✅ DDM for Android (6 and later), one APK for every phone: its own downloads (several
  connections, resume after a restart, Wi-Fi only, a schedule, folders per kind of file),
  torrents that play while they download, Dannex Player with gestures, subtitles and picture in
  picture; pairs with your computers by QR code, sends them links and videos from any app's
  Share, and saves the files they send; reaches them from anywhere, searches their torrents,
  sends them files and plays their videos; a widget, a Quick Settings tile, updates from GitHub

## Dannex 2.1.0

### Done

- ✅ The setup closes a running DDM by itself (it saves first), a silent setup too, and offers
  Dannex Player, ticked unless you untick it
- ✅ A torrent's unticked files never reach the disk; series picked by season or episode, samples
  and extras left out in a click; faster web seeds
- ✅ Safe by default: the Mark of the Web on every download, SHA-256 shown, VirusTotal with your
  own key, a warning before opening a program disguised as a document
- ✅ Updates that always finish: a cut-off download resumes, the proxy is used, the files go in
  all at once or not at all, and a failed setup starts the old copy again
- ✅ Link grabber as one plain list, each file under its real name and size; only split archives
  grouped; pages, broken links and duplicates left unticked
- ✅ Subscriptions: YouTube channels and playlists, podcasts and feeds whose new items download by
  themselves, never twice
- ✅ YouTube: the download button before the video plays, the full quality list about a second
  after the click, a whole playlist from its watch page, the sound in stereo (not 5.1 at three
  times the size)
- ✅ Share a link from any app on your phone to DDM, and send a finished file to the phone
- ✅ Convert to MP3, M4A, an MP4 for phones or a smaller video; send to OneDrive, Google Drive,
  Dropbox, iCloud Drive or a folder; per category, by itself
- ✅ Other servers with the same file help each download, once proven to have it: up to 7× faster
  from a slow server with mirrors
- ✅ Metered connections wait, downloads leave room for calls and games, data plans with cheap
  hours and caps, and **Why is it slow?** with a one-click fix
- ✅ Dannex Player, DDM's own player window: watch a torrent while it downloads, or without saving
  it (Watch now), subtitles in your language first, the next episode at once, where you left off
- ✅ Library: Continue watching, series by season with the next episode, movies and music, each
  played where it was left
- ✅ Find subtitles for any video, synced to the file when the service knows it: series with
  nothing to set up, films with your own free OpenSubtitles key
- ✅ LAN Boost: your computers share their downloads at local-network speed, paired by a code
  you compare on both screens

## Dannex 2.0.1

### Done

- ✅ Play while downloading opens the player instead of closing DDM; it has a button in a running
  torrent's progress window and is the first item of a playable torrent's right-click menu
- ✅ Linux .deb and .rpm copies install their update themselves (the system's password prompt, then
  apt, dnf, zypper or rpm), instead of opening it in an app store that couldn't read it

## Dannex 2.0.0

The first release.

### Done

- ✅ Downloads in several parts at once, each over its own connection, re-balanced to the last
  byte; a connection that goes quiet replaced within seconds; small files at full speed from the
  start; FTP too
- ✅ Resumes that hold: after a crash, a restart, a sleeping computer or a dropped connection;
  stopped downloads go on by themselves when the network is back; a server that stops sending
  parts sends the file again whole
- ✅ Download File Info as IDM users know it, opened the moment a download is handed over: the file
  starts arriving while you choose, the row joins the list only on Start Download or Download
  Later, and Cancel leaves nothing behind
- ✅ Every connection numbered in the progress window, however many are allowed
- ✅ Calm windows: a queue's downloads open none, downloads that finish together share one
  Download complete window, and nothing takes the keyboard from the program you're in
- ✅ File Properties on double-click, with the page each download came from; Show progress; X on a
  progress window stops the download; Columns... and calm list headers; IDM's default columns
- ✅ Queues and the Scheduler, the Speed Limiter, categories, duplicate handling, virus checking,
  a temporary folder whose leftovers are always cleaned up, Add browser..., a SOCKS proxy, Arrange
  files by any column
- ✅ Metalink files: Tasks → Open Metalink file... and Add Metalink for files of several parts,
  the publisher's mirrors, every file checked and only its bad parts fetched again
- ✅ File missing: a finished download whose file was moved or deleted offers Redownload or
  Locate...
- ✅ The browser extension, in the Chrome Web Store (Chrome, Edge, Brave, Opera, Vivaldi) and for
  Firefox: one click turns it off or on; the Download video button over videos and in feeds
  (YouTube, TikTok, X and more), with qualities at once and the sizes DDM downloads; right-click
  for any link (magnet links too) and for a page's links, images, videos and audio
- ✅ Videos and music from thousands of sites (YouTube Music, SoundCloud, Bandcamp, Boomplay among
  them), galleries, and copy-protected music and video said plainly
- ✅ Torrents and magnet links that say what they're waiting for, web seeds, and Torrent → Play
  while downloading (a player on this computer only, with seeking)
- ✅ The Link Grabber: columns, a button per kind of file, search, duplicates grouped, thousands of
  links at once
- ✅ The Site Grabber: sites that read offline, projects you can always come back to, one quiet batch
- ✅ Themes chosen from live pictures, with their own accent, icons, text size and row height, shared
  as a file; the notification area's tip and menu; What's new once after an update
- ✅ Comet, Dannex's own icon, everywhere; a new website of its own
- ✅ A setup in your language that installs everything for videos and music, finishing by itself
  once online, and adds the extension to your browser
- ✅ DDM's own plain wording in every window; Dannex's names on disk and in pages (.ddm.part,
  ddm.log), with earlier files carried over
- ✅ Help → Support DDM, About and Options link to Dannex's page on GitHub Sponsors
- ✅ 86 languages, right to left, keyboard and screen readers, day and dark mode, a portable
  version, a phone remote and a server mode

## Being worked on

These ship in a later version, when they're ready.

### Being built

- 🔄 Dannex Player's own settings, and a Start menu entry of its own

### Planned

- 📋 eD2k, what's left: Kad (finding sources with no server), obfuscated connections, source
  exchange between clients, the browser extension's Download with DDM on eD2k links
- 📋 Linux, what's left:
  screen readers (Orca) reading DDM's windows; browsers installed as a Flatpak (Firefox from
  Flathub may reach DDM through the desktop, as the Snap does: to check); native Wayland windows
  (`DDM_WAYLAND=1`) placing their menus, which needs popup windows the window library doesn't
  have yet, so XWayland stays the default; Vulkan as the default renderer (below)

### Shipped, still to confirm

In the code of Dannex 2.0.0; each waits on a check that only real hardware, a real site or the
person who reported it can make.

- 🔍 Helium on Linux and macOS: DDM offers it the extension through Helium's own services, now that
  the extension is in the Chrome Web Store; to confirm in Helium itself
- 🔍 Videos and music on sites that need a sign-in or show a robot check (Instagram, Facebook,
  LinkedIn, Pinterest, Reddit, SoundCloud, Boomplay): built and checked on test pages; to confirm
  signed in on each site

- 🔍 macOS: video look-ups in a copy of DDM a browser downloaded, without the Terminal command:
  the video helper's folder build, unpacked once and checked against its signed list; built and
  checked on macOS, still to confirm on a person's Mac
- 🔍 The Safari extension (macOS), part of the app: a click on a link to a listed file type, the
  right-click items, the button over videos and the toolbar button, from one
  source with the other browsers' extension. Safari gives extensions no way to see its downloads, so
  a download a page starts by itself stays with Safari. Built and its relay to the helper checked in
  the sandbox Safari uses; still to check in Safari itself, signed with a Developer ID
- 🔍 The browser's video button over a video in a feed sending the feed's address, where DDM finds
  nothing (LinkedIn, Facebook, and other sites with feeds): it now sends the post the
  video sits in (LinkedIn, Facebook, X, Instagram, Reddit, TikTok, Vimeo, Dailymotion, and a post's
  own link on other sites), else the video's own file, else it says to open the post; fixed, checked
  on a signed-in LinkedIn feed and Facebook's video page; Facebook's feed posts still to check
- 🔍 Downloads from FileHippo failing at once with 412 Precondition Failed: a link the site refuses
  to DDM now goes on from where the browser's own download of it had reached; fixed, still to check
  on FileHippo itself. A link pasted into Add URL has no such address to go on from
- 🔍 The window not answering while a file was dragged out of Download complete, for as long as the
  program under the pointer took: the drag now runs beside the window; fixed, to check with a
  real drag
- 🔍 A progress window's title bar buttons not answering: a window with a title of
  256 characters or more got the system's title bar above DDM's own; that part is fixed, shipped.
  Still to find: whether the reporter's window was one of them
- 🔍 macOS: Persian and other Arabic-script file names drawn as boxes in the download list:
  fixed, to confirm on a Mac
- 🔍 macOS: no icon in the menu bar, so closing the window quit DDM: fixed, still to confirm
  on a Mac
- 🔍 Windows: closing the window left DDM minimized in the taskbar instead of the notification area
  while its icon was there, among the hidden icons behind ^: DDM now keeps the window
  in the taskbar only when Windows says it has no icon of DDM's, not when Windows can't say where
  the icon is; fixed, to confirm on Windows 10
- 🔍 The window not answering for a few seconds while Windows makes a snapshot of the disk (a restore
  point or a backup): the log and the RSS feeds are now written beside the window, as the list
  already was; fixed, to confirm on the reporter's computer
- 🔍 Malay: a native speaker's check. The menus, toolbar and list columns were reviewed; 28 rows
  added since (menu items, the Grabber button, the torrent columns) are still machine-made

### Open questions

- 🔍 The window not answering for 8 s on Windows 10 with Intel HD Graphics 620 (#14), over before
  its report's snapshot: the window waited in Windows, it didn't run, and the computer had memory
  to spare. Most likely the wait #11 showed (fixed); the next report shows what held it
- 🔍 A 10-second freeze of the window after a night left open: the full report shows the
  graphics card's driver not answering while the display woke, not DDM. Its reports now say so,
  and DDM no longer builds or draws its main window while hidden (the graphics card is left
  alone there); to watch for again

## Planned

### Look and performance

- 📋 Pictures of DDM on Linux (GNOME, KDE Plasma, Cinnamon, Xfce) taken again with 2.0.0 on the
  Linux test machines (`tools/lab/linux-vm`), for the README and the getting-started help
- 📋 Vulkan the default on Linux and Metal on macOS, once real graphics cards have tried them (AMD,
  Intel and NVIDIA, X11 and Wayland, older cards without Vulkan)
- 📋 Benchmarks against Motrix and Free Download Manager: `tools/bench/others.py` times DDM, IDM,
  aria2 and curl today ([docs/bench](docs/bench/)); Motrix needs its own RPC running, and Free
  Download Manager has no command line to time, so it is compared by hand
- 🔍 HTTP/3: not now. DDM's HTTP library offers it only as unstable code, and on the measured line
  it brought nothing over DDM's separate connections
  ([docs/bench/speed-2026-11-27.md](docs/bench/speed-2026-11-27.md#appendix-a-http3-an-evaluation))
- 📋 Torrent web seeds of the older, rarer kind (BEP 17): DDM reads the common kind (BEP 19)

### Waiting on outside accounts

- 📋 The extension in Microsoft Edge Add-ons: one form for its store
  ([PUBLISHING.md](PUBLISHING.md)); Edge already installs it from the Chrome Web Store
- 📋 The Safari extension and the Mac version signed with an Apple Developer ID
