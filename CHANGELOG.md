# Changelog

Each release's notes on GitHub come from its section here (`## [X.Y.Z]`, see
`.github/workflows/release.yml`).

## [Unreleased]

### Torrents

- **A film's picture and story show by themselves,** without a button to press: in Add torrent, in
  torrent search, and now in the download list too, where selecting a torrent that is a film or a
  series opens the details pane with them. Close the pane there and it stays closed; **View →
  Details pane** brings it back. The pane now scrolls where the window is too low for all of it.
- **Films are found under many more names:** a site's name before the title, "Extended Cut" and the
  like after it, two titles with "AKA" or in two alphabets, a title with a year of its own, "Part II"
  and "2", a title in another language, whole seasons. A film that isn't surely the right one is
  still not shown.
- **What is sent changed:** DDM asked before it looked a title up; it now does so by itself for the
  torrent you look at. The Movie Database is sent the title, the year and your language, nothing
  else, and nothing for a private torrent. Untick **Look up a film's picture and story** in
  **Movies → Settings...** to stop it. If you had chosen **Don't ask again**, it stays off.

### Movies

- **Continue watching and Watch later show the picture of a torrent's film,** with its title, and its
  story under the pointer.

## [2.5.0] - 2026-12-27

### Movies

- **Movies, a page of films to look through.** Films in the public domain and openly licensed ones
  play at once (**Watch now**) or download; every other film and series can be searched and read
  about: its picture, story, cast, length, seasons and episodes, trailer. Pictures and descriptions
  come from The Movie Database (TMDB), asked only once you open the page. Films that aren't free to
  share have no Watch now; one already in your Library plays from there.
- **Continue watching.** A film opened with Watch now and closed before its end waits on the Movies
  page with how far you got, and goes on from there: nothing is fetched again. What you watch clears
  itself away: an hour after its end, two weeks after you last watched it, or sooner when these films
  take more than 20 GB or the drive fills up. One you hadn't finished moves to Watch later, your
  place remembered. **Settings...** there changes the days and the size, or saves everything.
- **Watch later,** a list of films and torrents to come back to. Nothing downloads until you ask.

### Torrents

- **Add torrent shows what a film or series is:** its picture, year, rating and story beside its
  files, the main film already chosen, episodes by season with their names. DDM asks before it
  looks a title up, and never for a private torrent.
- **Watch now opens only the player,** not the download's window as well. Save (in the player, the
  progress window and the list) keeps what you watch as an ordinary download.
- **Watch now of a torrent already in your list plays that one** instead of saying it is there.
- **A torrent's hash alone,** pasted in Add torrent, Add URL or Search, is taken as its magnet link.
- **Saved searches.** Tick **Tell me about new ones** beside Search's filters and DDM tells you when
  it finds a new torrent for those words. It only tells you: nothing is downloaded by itself.
- **Choose a torrent's name as you add it,** and add several torrents with one answer: the folder
  and the choices of the first go for all of them.
- **Download a file first.** Right-click a file in the Files tab or the Torrent files window; its
  mark shows it comes before the others. A box finds files by name in a torrent of many.
- **Each torrent can share its own way** (its progress window), whatever Torrent settings say for
  the rest, and sharing can stop once enough others share it.
- **Right-click a torrent > Torrent > Trackers...** shows its trackers, adds and removes them, and
  **Save .torrent file...** keeps a copy.
- **A torrent nobody is sharing steps aside** in a queue, so the next one can download, and is tried
  again later.
- **More settings** (Torrent settings > More...): trackers to ask when nobody shares a torrent, a
  folder whose new .torrent files are added by themselves, files to leave unticked by their names,
  and encrypted connections.
- **A drive that is full or a folder DDM can't save in is said before the download starts.**
- **The torrent engine is newer:** it dials its peers again at once when the network comes back,
  makes a torrent's files only when their first data comes, and opens fewer of them at a time.
- Fixed: **Delete with its files** left a finished torrent's files on the disk, and those of a
  gallery or of a torrent that came through a debrid account, finished or stopped. It deletes the
  files DDM saved, and never others in the same folder.
- Fixed: files of a photo gallery stopped and started again later weren't all marked as downloaded
  from the internet.
- Fixed: a finished torrent wasn't shared again when you turned sharing back on, raised a limit, or
  when the network adapter changed.
- Fixed: files you had deleted from a shared torrent were downloaded again at the next start.
- Fixed: a torrent sent from DDM's page on the phone that couldn't be added simply never came. The
  page says why now.
- Fixed: a torrent's progress fell to 0 % for a moment while its files were checked or one more of
  them was ticked.
- Fixed: OK in File Properties was refused for a torrent not finished yet, and the Torrent files
  window showed files as whole before they were.
- Fixed: the command line follows Torrent settings, and RSS feeds keep their place after an error.

### Dannex Player

- **A video or a song plays while it downloads.** Click **Play while downloading** in its progress
  window, or right-click it in the list. DDM brings the part you watch first, wherever you go in
  it, and the rest of the file after it. Torrents already played this way.
- **Changing the sound track or the subtitles while a film streams no longer stops everything.** A
  subtitle file that comes slowly no longer holds up the other buttons, and the player starts again
  as soon as it has enough, rather than after a fixed wait.
- **A film resumed in its middle plays on sooner:** the short stop after its first picture is no
  longer taken for a slow network.
- **Waiting is shown, and says for what:** opening, finding the place, changing the sound, or the
  network, with how fast the film comes.
- **The next episode** is offered at an episode's end, and the sound and subtitles chosen for one
  episode are kept for the next.
- **Moving along the bar shows the picture there,** and the parts already downloaded show in it.
- **More to set:** how subtitles look and where they are, quieter nights, louder speech, a sleep
  timer, a small window that stays on top, repeating a part, and a page of every key (press ?).
- **A file that can't be played says so,** instead of the player closing with no word.

### Videos

- **Whole playlists and channels.** Paste a playlist's or a channel's address, or choose **Whole
  playlist** under the button over a video: DDM lists every video, you untick what you don't want,
  and they come in one quality, each playlist in its own folder, numbered in its order. A channel
  shows its playlists too, to take one or several. **Keep it up to date** downloads new videos as
  they are published.
- **Subtitles in the languages you choose, for every video of a list,** the uploader's or the
  site's automatic ones, beside the file or inside it. DDM says which videos have none.
- **A channel's Shorts and live streams** are offered beside its videos, and a playlist that stops
  halfway says why.
- **More kinds of picture to choose from.** One that plays on TVs and older phones too, and behind
  **More choices...** every kind the page has: HDR, 50 or 60 pictures a second, MKV, the picture
  without its sound. A dubbed video has a **Sound** list: one language, or several in one file.
- **Chapters are kept in the file,** or saved as one file each. A song gets the video's picture as its
  cover, and its name and artist.
- **Subtitles alone** can be saved, and a stream's own subtitles are offered.
- **A long stream is ready as its last piece comes,** and can be kept as TS.
- **A live recording is never lost.** What came before a stop, a crash or a lost connection is joined
  with the rest. A broadcast that breaks off or stalls is recorded on by itself, and DDM says where
  the gap is. A recording of the sound alone stays sound.
- **Another video clicked while Download video is open** brings that window up, which says how many
  wait. Before, nothing seemed to happen.
- Fixed: an upright video (a Short, a TikTok, a Reel) was listed by its height, 1080p as "1920p", and
  "up to 1080p" for a playlist or a subscription took a smaller copy of it.
- Fixed: "up to 480p" of a video that has only larger pictures failed. The nearest one comes now.
- Fixed: the browser button's menu listed one file on two lines (TikTok). It is one line now.
- Fixed: streams with a missing piece or a compressed key, sites that turn programs away, and videos
  given only in small pieces or after a wait. A video saved with a gap says so when it is complete.
- Fixed: videos behind an antivirus' or a company's certificate, or a proxy's configuration script.
- Fixed: some YouTube videos needed a program that isn't on every computer. DDM gets what it needs by
  itself.
- Fixed: on Linux and macOS, Pause now stops all of a video's download.
- Fixed: the same stream opened from a second tab was downloaded twice, and adding a playlist to a
  queue started the downloads you had paused in it.
- Fixed: a quality, a sound or a name chosen while DDM was still getting its video helpers, the first
  time, went back to the first one once they were there.

### Downloads and the network

- **One download over several internet connections at once:** Wi-Fi, a cable and a phone together
  (Options > Connection; off until you turn it on). The progress window shows what each one
  brings, and each can have its own speed limit and data allowance.
- **Command line: `get --networks`** downloads over the connections you name.
- **Speed and time left hold steady** instead of jumping with every pause of a connection, and the
  progress bar no longer moves faster while the mouse is over it.
- **The last parts of a file are shared out by each connection's speed,** and a connection that
  goes silent no longer holds up the end.
- **Why doesn't it connect?** Right-click a download that failed: DDM looks for what keeps it from
  its server (the network, a sign-in page, a proxy, a VPN, the firewall, the clock, the server or
  its certificate) and offers the button that mends it.
- **A server that is down is waited for,** for about a day, asked less and less often. A site that
  takes DDM for a robot is left alone for a while, all its downloads with it. Options > Downloads
  says how often a failed download tries again.
- **Sites with settings of their own** (Options > Connection): connections, User-Agent, headers and
  proxy. A server with a certificate of its own, such as your NAS, can be allowed by its
  fingerprint, for that very certificate alone.
- **A running download's number of connections can be changed,** and a stopped one's request
  (User-Agent, headers, sign-in) and other addresses of the same file.
- **Link grabber lists whole folders to tick:** an FTP server's, "Index of" pages, Google Drive,
  GitHub releases and Hugging Face. It also reads the links of a page you paste.
- **Pause all downloads of one site** from the right-click menu. A radio station's stream, which
  never ends, can be stopped and kept.
- **No proxy connects straight to the server,** also when Windows has a proxy set, and **Use system
  settings** follows Windows' own.
- Fixed: a proxy or a DNS server chosen in Options is used for share links and when a video's
  servers are checked too.
- Fixed: a download you had paused stays paused after DDM starts again, when a playlist or links are
  added to its queue.
- Fixed: a download whose connection kept breaking off in the middle of the file goes on by itself
  once the network is back, as one that couldn't connect did already.
- **A link that ran out is looked for again on its page** by itself, and the download goes on.
  WeTransfer links download the file behind their page.
- **Command line:** it goes out as Options say, `--proxy` sets another way for one command, and
  videos come in their best quality.
- **The network adapter you chose holds from DDM's first moment,** for everything DDM sends:
  torrent search, eD2k, trackers, the command line and crash reports too. Reaching DDM from
  anywhere is off while an adapter is chosen.
- **Sending many files to a phone, selecting thousands of downloads, a torrent's long file list and
  adding torrents no longer hold DDM's window.** A thousand small files reach a phone in a
  fraction of a second instead of a minute.
- Fixed: a page, a message or a file cut short was listed as a complete download, and a good file was
  thrown away over a wrong checksum from its server.
- Fixed: a fast download to a slow disk stood still for seconds at a time, and Pause waited for all
  of it to be written.
- Fixed: a file replaced on its site while it downloaded could be put together from its old and its
  new version.
- Fixed: a torrent through a debrid account fetched every file instead of the ticked ones, or none.
- Fixed: file names with `%20` in them, cut inside a word, or left empty.
- Fixed: a link made for IPv4 was refused over IPv6, and the other way round. DDM asks over the other
  one.
- Files sent from a phone are checked as downloads are, crash reports leave names and addresses
  out, downloads an AI assistant starts stay in your download folders, and aria2 programs on the
  network need a longer secret.

### Files and folders

- **Deleted files go to the Recycle Bin** (the Trash on macOS and Linux). Delete's question has a
  box to delete them for good instead, and names the files that have no bin to go to. What came in
  of an unfinished download is still deleted for good.
- **A stopped download can be moved,** to another drive too: Move/Rename takes what it has so far
  along, and it goes on there.
- **Downloads > Delete All Missing...** takes finished downloads whose files are gone off the list.
  It looks first and asks; files on a drive that isn't connected don't count.
- **Free space is shown where you choose the folder,** less what running downloads still need, and
  downloads running together are counted together, so they no longer fill the drive between them.
- **A folder DDM can't save in is said at once:** in Download File Info, in Options > Save to, and
  at DDM's start, with another folder to choose.
- **Categories can take certain sites,** know more file types, and one folder can take every
  download (Options > Save to). Batch download can save to a folder of its own.
- **Archives' passwords are remembered** for the next ones (Options > Archives turns it off and
  forgets them). An archive whose folder is there already is extracted beside it, and right-click >
  Stop extracting ends one.
- **Single files out of a ZIP.** Preview in Download File Info has a box at each file now:
  **Download ticked files** gets those alone, unpacked, without the rest of the archive.
- **Finished archives are tested.** The damaged part of a ZIP is downloaded again by itself, not
  the whole file, and an archive that stays damaged says so (Options > Archives).
- **An unfinished download can go on at another computer:** right-click > Export unfinished
  download..., then Tasks > Import > Unfinished download... there.
- Fixed on Linux: a file with a long name in Chinese, Japanese, Russian or another language with
  letters of its own couldn't be saved, its name being too long for the disk.
- The window that says 7-Zip is needed can be told not to come back, and on Linux it names the
  package to install.
- Fixed: archives are unpacked more safely, 7z and RAR ones too, and one odd name in an archive no
  longer stops the rest.
- Fixed: a file moved to another drive has its own name there only once it is whole.

### Your list of downloads

- **A copy of the list is kept each day.** Tasks > Import > Earlier copy of the list... shows them
  by date and brings their downloads back.
- **A list that can't be read is said at start,** with the copy used instead.
- **Downloads that were running when DDM ended unexpectedly go on** at its next start.
- **A list to import can be in Windows' Unicode format** (UTF-16).
- Fixed: after a power cut, a download could begin again as "(1)".
- Fixed: a switched-off network drive held DDM's start up for many seconds.
- Fixed: DDM didn't start, and didn't say why, when it couldn't write in its own folder. It says so
  now, and which folder.

### DDM keeps running

- **When the graphics driver stops, DDM draws another way and goes on,** with your downloads,
  instead of closing. It says so once, and tries a new driver again.
- **DDM says when some of its own files are missing** or damaged, as after an antivirus program took
  one away.
- Fixed: DDM could stop answering for good when Explorer started again.
- Fixed: on a busy Linux computer, opening a window could end DDM, and a font it can't draw with
  could keep it from starting.
- Fixed: a slow disk (a file, a sound or a font read from it) or a browser that didn't answer could
  hold DDM's window.
- Fixed: when two things failed at the same moment, DDM told you only one of them.
- Fixed: the log stayed empty after the disk refused it once. It now says why a download failed,
  without addresses or names.
- Fixed: freezes are reported again, and a computer waking from sleep isn't taken for one.
- Fixed: a saved sign-in is used only for the folder it was saved for, and a secure DNS server is
  found through the network adapter you chose.
- Fixed: after a start while other programs kept the computer busy, DDM drew its windows without
  the graphics card for a week. It now tries the card again an hour later.
- Fixed: on Windows without a graphics card's driver (some virtual machines, Remote Desktop), DDM
  kept the processor busy all the time.
- Fixed: while the clipboard couldn't be read (another program held it, or a Linux desktop without
  one), DDM drew its windows several times a second instead of resting.

### The list and DDM's windows

- **DDM's own windows wait while you watch a film, play or present.** Download complete and the like
  no longer open over a full-screen program or a locked screen. What finished meanwhile shows in one
  window afterwards, and **Later** puts it off for half an hour, an hour, eight hours or until DDM
  starts again. Off in **Options > Downloads > How DDM's windows open**.
- **A details pane beside the list** (**View > Details pane**): the selected download's picture,
  state, size, speeds, folder and dates, with its file and folder a click away.
- **New columns to tick:** **Status icon** (a small picture), **Length** (how long a video or a song plays),
  **Average speed** and **Saved to**. A finished download whose file is gone is drawn fainter.
- **Drag downloads** onto a queue or a category, and on Windows out of DDM's window: the finished
  ones' files are copied where you let go. Hold **Shift** and they are moved there instead, as from
  **Download complete**'s handle too; the list then names their new place.
- **A small window with the running downloads** (**View > Small window**) stays in sight while you do
  something else, and a click on the tray icon can show the same list (**View > DDM tray icon**).
- **A key of your choice shows or hides DDM from any program** (**View > DDM tray icon**).
- **Take your settings along.** **Tasks > Export > DDM settings** saves them to a file, with your
  passwords only if you ask, locked with one you choose. **Tasks > Import > DDM settings** lists what
  would change and takes what you tick.
- **When all downloads are done** (Downloads menu): close DDM, sleep, hibernate or shut down, once,
  for tonight, after a countdown you can cancel.
- **Windows open where you left them,** each kind at its own place and size, also between two
  screens of different scales. Link grabber, the Scheduler and Download File Info can be made larger.
- **Link grabber** selects several links with Ctrl and Shift, takes magnet links, and adds to the
  queue you choose. When a look-up fails its column says in a word or two what to do, and the whole
  sentence when you point at it.
- **The Scheduler's files** can be selected several at a time and dragged to their place.
- **A web page's address offers its files.** Download File Info says **Web page**, and **Files...**
  lists what the page links to in Link grabber.
- **Links from the clipboard:** copy several and Link grabber opens with them, or use **Tasks > Import
  > From the clipboard**. **Export > To the clipboard** copies the addresses of the selected
  downloads. A link DDM has already isn't asked about again. Link files (`.url`, `.webloc`) can be
  dropped on DDM.
- **Speeds in bits,** as internet plans name theirs: **Options > Regional > Show speeds in**. The speed
  limit shows beside the speed under the list.
- **Keep the computer awake while downloading** (Options > Downloads), and Statistics counts failed
  tries and can be switched off.
- **macOS and Linux:** the running downloads' progress on DDM's icon in the dock.
- **Windows:** a download's own window shows its progress on its taskbar button too.
- **The keyboard reaches the toolbar:** Tab goes from the list to the categories to the toolbar, where
  the arrows move and Enter presses.
- **A name typed in Save As that another file has is asked about:** replace it, or keep both. **...**
  beside it opens the system's Save window, for the folder and the name together.
- Fixed: **turn off, sleep or close "when done" no longer cuts off other downloads** still running,
  and **Close DDM when done** closes it even when closing the window goes to the notification area.
- Fixed: **Windows shutting down or restarting, and logging out on Linux and macOS, no longer lose
  the list's last changes** and the downloads' last seconds. DDM saves and ends by itself.
- Fixed: Enter on a check box in Options changed it and pressed OK at once, the other way round.
- Fixed: Left and Right in Add URL's address and in Save As moved to the next button instead of along
  the text; Alt alone opens the menu bar, and Alt+Tab no longer leaves a menu open.
- Fixed: a letter that runs a menu's command was typed into the box under the menu too, and **Copy**
  in a right-click menu copied nothing after Select all.
- Fixed: on Windows 10 with a theme that draws its own title bar, a black band covered the window and
  clicks landed above their button.
- Fixed: with such a theme the main window's title bar was higher than the other windows' and its
  buttons hung below the window's top, and the window was a little taller at every start.
- A drop-down's list starts at its box, its choices right under the box's own text and as wide as
  the box, in right-to-left languages too: they were 33 px beside it. A thin bar marks the choice,
  and a list with no room under its box opens above it instead of over it.
- Fixed: in Download File Info, **Category** stood above the line of its box, and in a download's
  window the caption of the connections' bar was beside its middle.
- Fixed: a screen reader called the drop-down after **When done, turn off the computer** by the next
  line's name.
- Fixed: the lines of a download's empty speed graph ran through its words "No speed data yet".
- Fixed: after DDM was ended by force or the power went, a download that went on showed no speed in
  its graph, its average and Statistics until it had caught up with where it was.
- Fixed: a paused download's window went on saying "Receiving data..." for each connection.
- Fixed: in the dark default look, orange texts such as the note in **Options > Accounts** and a file
  to be careful with were too dark to read easily.
- Fixed: the times in **Subscriptions** and **RSS feeds** follow the clock chosen in **Options >
  Regional**, and **Language**'s search box no longer covers its introduction in some languages.
- Fixed: the Categories pane put up a scroll bar under its tree when every name fitted, such as
  **All Downloads (13)** at its usual width.
- Fixed on Windows: with a style theme, DDM's windows minimize, maximize and come back with Windows'
  own animation, as other windows do, and **Minimize to the notification area** works from the
  theme's own title bar too.
- Fixed on Windows: a window left off the screen when a monitor is unplugged, a laptop leaves its
  dock or the resolution gets smaller comes back onto one while DDM runs, and returns to its place
  when the monitor does. Windows still in reach don't move.
- Fixed on Windows at 125 %: i, l and the Turkish dotless i ran together with the letter after them
  in DDM's windows.
- Fixed: two of the Scheduler's check boxes and two of its lines were a pixel beside the others.
- Fixed on Windows: with a style theme, a window opened from DDM's main window (About, Delete) had a
  taskbar button of its own and could end up behind it, and as it closed the keyboard could go to
  another program. It belongs to the main window now, as with the other themes.
- Fixed on Windows: after DDM was minimized and brought back with one of its windows open (About,
  Delete, Options), closing that window left the keyboard with the taskbar. It goes back to the
  window it was opened from.
- Fixed on Windows: emoji from 2017 and later in a file's name were boxes.
- Fixed on Windows: DDM's window no longer stops while Windows takes its time to say whether it is
  in light or dark mode, and a new mode, accent or contrast theme shows at once, also when DDM is
  opened from the notification area.
- Fixed: a video's **Address** in File Properties and Download complete was its page's. It is now
  where the file came from, and the page has a line of its own.
- Fixed: a window could open out of sight on a second screen with another scale, the main window
  too: it opens on the screen it was left on.
- Fixed: clicking a download link twice opened two windows for one file; two different files of one
  address were taken for the same.
- Fixed: the computer's clock set back started or stopped every queue; **Download Later** followed by
  Cancel stopped the download; a queue's **Once on** date was forgotten when its start time was
  unticked for a while.
- Fixed: a queue with a download you had stopped never ended, so what you set for when it is done
  never came. It is done without that download now; stopping its last one only stops the queue.
- Fixed: menus stayed on the screen when DDM's window was hidden, and a quick Ctrl+click counted as a
  plain one on a busy computer.
- Fixed on Linux: DDM froze at start without a session bus, its window could vanish right after it
  came back from the tray or come back smaller, and menus ran off the screen's edge.
- Fixed on macOS: windows you asked for opened behind the browser, a click on the Dock icon didn't
  bring DDM's window back, and Cmd+W closed nothing.
- Fixed: a number box left empty, such as the download limit's, gets back the number it had; Batch
  download keeps the zeros typed before a number (**001**).
- Fixed on macOS: DDM stayed light after the system turned dark; Chinese could be drawn very bold.
- Fixed on Linux and macOS: **Start with the system** was ticked though the program it started was
  gone.
- Fixed: on a computer without a graphics card a pale line could lie over the title bar of the
  Metro, Breeze and other themes with a title bar of their own.
- Fixed: in some languages a word here and there stood in another language's letters.
- Fixed: in Arabic and other right-to-left languages the turning mark of a look-up stood at the far
  side of its window, away from its words, and a date's time was read before the date.
- Fixed: in Arabic and other right-to-left languages an upload speed stood the wrong way round in the
  list; in the Scheduler long column titles (German) ran over the next column.
- Fixed: in Arabic and other right-to-left languages a long path in a box (Save As) showed its start,
  the file's name cut off.
- `--version` and `--help` answer in the terminal instead of opening DDM.
- Screen readers hear the progress window's figures, what the small buttons of Download File Info do,
  and which tab of how many is open; a size just under a megabyte reads 1.00 MB, not 1024.00 KB.

### Windows and the browser extension

- **Open is quicker, and works where a company blocks PowerShell.** A file, a folder or a web page
  goes straight to its program. When you cancel Windows' security warning it isn't asked again.
  With no mail program, Tell a friend's **Email** copies the message for you.
- **Test browser integration tells the truth about every browser on the computer:** whether DDM's
  extension is connected, its version and where it came from, with one button for what to do next.
- **DDM finds more browsers, and Edge can offer the extension by itself,** as Chrome does. A switch
  turns these offers off.
- **Check for updates moves steadily,** says when the line is slow or offline, and tries again
  within seconds. An update goes to the copy of DDM that asked for it, your downloads go on after
  it, and one cut off halfway is undone at the next start. After an update the old
  program goes as soon as it has closed, not at the next start.
- **The download button shows over more players, before a video plays too,** and keeps its video on
  a tab left open for hours. A video opened in a shared Google Drive folder downloads from its
  player.
- Fixed: a song picked under the download button on some music sites was saved under its server's
  file name instead of its artist and title.
- Fixed: on a slow connection, the download button's menu closed by itself over a song whose player
  loaded it again.
- Fixed: the download button was missing for a song that starts silent and fades in, as on internet
  radio pages.
- Fixed: a question of DDM's could stay above the program you went to, when that program's own
  window is kept on top.
- Fixed: file names in rarer scripts (N'Ko, Tifinagh, Yi, Thaana, Mongolian, Canadian syllabics and
  others) showed as boxes on Windows.
- **The links of all your open tabs in one list.** Right-click a page or DDM's button in the browser
  and choose **Download links from all open tabs**: Link grabber lists every tab's links with their
  names and sizes, to tick all, by tab or one by one, and saves them to one folder. Choose the sites
  whose tabs are read, and let DDM close the tabs you took files from.
- **Link grabber's search takes a size:** `>100 KB` leaves a page's icons out.
- Fixed: on a page full of players, each one's button sends its own video, and Safari takes a link
  whose file type is written in codes (`Report%2Ezip`).
- **Links handed over while DDM is busy are neither lost nor downloaded twice,** and a download
  taken from the browser keeps its name, page and cookies.
- **A PDF, a song or a video a page shows inside itself goes to DDM too,** like one opened from a
  link, when its type is in **Options > File types**. To keep them showing on a site, add it to the
  excluded sites there; for all sites, untick **Also take files the browser would open**
  (**Options > General > Keys...**).
- **A magnet link clicked in a page goes to DDM** when DDM opens magnet links, and **Download all
  links** takes any number of them.
- **Linux:** DDM can be pinned to the dock, has its page in the software centre, and Firefox
  installed as a Flatpak can reach it. **macOS:** a .torrent opened in Finder, a magnet link and
  an eD2k link reach DDM.
- **Long languages fit.** In German and other languages with long words, check boxes, buttons and
  notes in Options, Customize toolbar, Choose columns and Keyboard shortcuts are no longer cut off.
- **The Metro, Luna, Aero and Aqua themes' title bars** are closer to the systems they follow, and
  their buttons are sharp at every display scaling.
- **An empty RSS or Subscriptions window says what to do** in the list itself.
- **A list of tens of thousands of downloads** no longer holds the window for moments while
  nothing happens (three seconds at a time with 50,000), and its files are looked for less often.
  Deleting thousands of downloads at once, which held the window for many seconds and could take
  gigabytes of memory, is done at once.
- Fixed: in a low window, Search's details lost a torrent's files; they scroll now.
- Fixed: File Properties wrote the last try's date in English in every language, and cut off its
  Browse button's word in some.
- Fixed: the crash report window, left open, kept drawing itself every second.
- **Screen readers name every box by its own label,** also where a window draws the label after it
  (Download video's From and Subtitles).
- **Right to left,** a site's English error message reads in its own direction.
- **Delete asks in plain words,** and names a download that isn't complete yet.
- **The extension's pages show when they wait:** Pair and Check for updates turn a small ring until
  the answer comes, and a switch isn't shown off before its setting is known.

### DDM for Android

- **A browser of its own.** Its round button counts what a page holds, videos, songs, subtitles,
  files and pictures: tick several and save them together. Tabs come back after DDM was closed,
  private tabs leave no history and no sign-ins, bookmarks come in from any browser, and a shield
  stops ads and trackers. Files behind a sign-in come too; a site's cookies never go to another one.
  It can be the phone's browser, and take the downloads of Firefox and other browsers.
- **Videos without a computer.** Share a video's page or open it in the browser, and choose the
  quality, the sound alone, subtitles or only a part. Whole playlists and channels too, and live
  broadcasts recorded until you tap **Stop and keep**.
- **Queues with names:** days, hours, files at once, a speed, Wi-Fi only, only while charging, and
  what happens after the last download. They start while DDM is closed, and are put in order by
  dragging.
- **A new Downloads page:** counts on every filter, search, sort, pictures, Undo after Remove, and a
  page for each download with its connections and its speed over the last minute. **Use a new
  address** goes on with a download whose link expired; **Checksum** compares a file with its site's
  code; **Add several** takes a whole list of links.
- **Downloads come back by themselves** after the phone ended DDM, after a restart and when Wi-Fi
  gives way to mobile data. A card shows the one or two switches your phone's maker asks for.
- **A torrent sent to your computer says what came of it:** downloading there, waiting in its queue,
  its files already there, or why it couldn't be added, with **Try again**.
- Fixed: a large download stopped with "The phone is full" when it went on after a restart.
- Fixed: the same file again, after installing DDM again, is numbered instead of failing.

## [2.4.5] - 2026-12-16

### Videos and music

- **Songs whose key the site gives its own player alone now download (Boomplay and other music
  sites).** Such a site answers the key only to its player: with a header the player adds, only
  once, or at another address than the song's list names (Boomplay's player asks its own
  address for each song's key). DDM's download then waited on "Connecting..." and ended with
  "The stream's key was refused to DDM". Now the extension keeps the key the player got, in the
  page, checks it by decrypting the song's first piece, and hands it to DDM with the song; when
  DDM still has to ask, it asks as the player did and reads the song's list again first. A key
  goes with its own song only, never another's, and is asked for before the song's pieces, so a
  refused one no longer takes back what had arrived. Checked on Boomplay in Brave: the song that
  failed downloaded whole and plays to its end; and on test sites that behave this way, in Chrome
  and Firefox.

- **A song playing in a site's player bar is named by that song,** wherever the page is (the
  site's home, a search, a list). On Boomplay, whose player names no song to the system and whose
  bar also holds its whole play queue, the file took the page's title ("Download Music on
  Boomplay - Home of Music") unless the song's own page was open. Now only the song shown in the
  bar counts ("Artist - Song.mp3"), never a song of its queue. The same rule holds on every site
  with a player bar.
- **The Dannex Player looks and works better.** The controls use Windows' own typeface. A song
  has its own view instead of a black window: its cover, or a tile with a note, its title and who
  sings it, and bars that move while it plays. A video's title shows at the top in a window too.
  A new Settings button repeats the file or the list, shuffles it, changes the picture's shape and
  saves a picture into Pictures (also the S key), each said in the player's own style.
- **Add files... in the player's playlist opens its file picker above the player,** never behind
  it, where it couldn't be seen.
- **A stream's pieces are kept when its key is refused,** so playing it again in the browser and
  downloading it goes on from them; a key server that answers with something other than a key is
  said to refuse it, rather than making the stream's addresses look expired. A playlist that
  answers "busy" (429, 503) when a stream starts is asked again, as its pieces are; a piece that
  breaks off again and again while the network works ends the download after a while, saying so,
  instead of being tried forever; and Stop stops at once while a stream's list is asked for again.
- **Delete with files removes all of a video's leftovers,** including the parts of a stream DDM
  read from the browser itself.

### Downloads

- **A finished download never replaces a file that appeared under its name meanwhile.** Moving a
  large file from DDM's temporary folder onto another drive takes minutes; a file saved under the
  same name in that time (a browser's download, your own) stays as it is, and the download takes
  the next numbered name. The same holds for files sent from a paired phone or computer, and two
  files of one name sent at the same moment no longer write into one part file.
- **A download that finishes while LAN Boost or a paired phone is reading it no longer fails at
  100%** ("part file still in use").
- **An FTP transfer cut short is never taken for a whole file** when the server doesn't say the
  file's size: DDM now reads the server's word that the transfer completed.
- **A download link that expires again and again is retried at a measured pace,** not as fast as
  the site answers, and gives up after the usual number of tries.
- **aria2 programs can choose a download's folder only inside your download folders.** Any program
  on this computer may talk to DDM's aria2 address once it is turned on; a folder of its own
  choosing could have put a file anywhere.

### Dannex for Android

- **Downloads from Firefox on the same phone open in Dannex's sheet** (with the extension's
  switch on). Such a link only ever asks: any web page could open one, so it never starts a
  download by itself, even with a remembered choice, and never pairs a computer.

### Windows

- **Download File Info and Download complete no longer redraw their icons on every frame.** While
  either window was open, the main window's drawing kept throwing away the icons it showed, so it
  drew pictures that were already gone ("Missing texture" in DDM's log, dozens of times a second)
  and made them again each time. Each icon is now kept as long as any window shows it.
- **DDM's log tells how long a window took to open once.** A window shown again while still open
  (Add torrent after Download Now, Why is it slow? after Check again) was logged as if it had
  taken 25 s, and once 99 s, to open; it had opened in a twentieth of a second.

### Browser extension

- **A private window's or a Firefox container's download never carries another window's
  cookies or headers.** What the browser's own request sent is kept for its own store only, and
  a newer request that sent nothing forgets the last one's.
- **The keys that take the file a click leads to keep working until that file comes.** Another
  part of the extension cleared their rule as it updated its own; a download from another site
  meanwhile used the take up; and a take restored after the browser woke the extension again had
  no end.
- **A private window's download sent to another DDM stays private there.**
- **Firefox for Android can hand downloads to Dannex for Android on the same phone.** Switch on
  "Send downloads to Dannex on this phone" on the extension's status or options page: a file
  Firefox would download then opens in the app's own sheet (Firefox asks first), where you choose
  to download it on the phone or on a paired computer. Downloads in private tabs and form
  downloads stay in Firefox; without the app, Firefox opens the page where it can be had. Off
  until switched on, so a phone without the app keeps its downloads as before.
- **Pages that check for news again and again (Facebook, Instagram, X) no longer make the
  extension read each answer once more for every check before it.**
- **The button over videos stays on the video on every page.** A page's own style on its whole
  page (a zoom, a transform, or the browser told to expect one) moved the button away from the
  video: up and off the window as the page scrolled, or off to one side, even past the edge of an
  embedded player where half of it couldn't be clicked. The button now checks where it shows and
  puts itself right, and its menu follows it. Checked in Chrome and Firefox: under each such
  style, the button sits at the video's corner and a click on it sends the video; before, it
  showed 150 px above the video.

## [2.4.4] - 2026-12-15

### Downloads

- **Links that stop working part-way through a download** (WeTransfer's, and other links signed
  for a limited time): such a link refuses new requests once its time is up, while the parts
  already on their way keep coming. When a connection finished its part and took over the end of
  another's, DDM cut the other part short there and asked for that end anew; refused, the
  download stopped with 403 Forbidden near its end. Each part now goes on past its end while
  nothing has arrived for the part after it, as far as its own answer runs, and only a part no
  answer brings is asked for again. A WeTransfer link whose 10 minutes ran out part-way: 2.4.3
  stopped at 96 %, the file now comes whole; in the lab, 48 MB on 8 connections from a link that
  expired after 6 s: one run in two failed, now 7 runs of 7 complete.

### Torrents

- **Videos from torrents start sooner.** On a test swarm of six peers of different speeds, a video
  played while it downloads got its first bytes in 2.5 s instead of 4.2 s (and 4.2 s instead of
  9.3 s at its slowest), its end (where an MP4 or MKV usually keeps the index a player reads before
  the first frame) in 4.1 s instead of 12.7 s, its first 8 MB in 10 s instead of 20, and a jump to
  the middle in 4.2 s instead of 6.8 s. The piece a player waits for now comes from up to three
  peers at once, each from another place in it, and a video's end comes right after its first
  piece. Slow peers leave the next pieces to faster ones. While a video plays, each peer is asked
  for only about two seconds of data ahead, so a jump forward doesn't wait behind older requests.
  And when a player has stopped to wait, its pieces come before any other's.
- **Torrents your debrid service already has start at once:** with a TorBox, Premiumize or
  AllDebrid account, DDM first asks the service whether it has a torrent already (a magnet link
  from anywhere, or Add torrent's **Download Now**). If it does, the torrent comes from the
  service at your account's speed, ready at once, and the list says **From TorBox's cache** (or
  your service's) as it starts. If it doesn't, or doesn't answer within 3 seconds, the torrent
  goes to peers as before. It is on by default, in **Options → Accounts**: **Take torrents the
  service already has from it (they start at once)**. Real-Debrid no longer says which torrents
  it has, so its torrents go to peers unless you send them all to it.
- **Play while downloading, for a torrent from the service:** the Dannex Player reads its files
  from the service's own link, so you can skip anywhere at once. A link that can't skip plays from
  the file as DDM downloads it.
- **A peer that didn't answer is tried again after 2 s** instead of 10, then at the same pace as
  before. A magnet's file list and a torrent's first pieces no longer wait 10 s on a peer whose
  first try was lost.
- **A magnet link's files in about a second, if you want:** Torrent settings has a new switch,
  **Also ask torrent cache websites for a magnet's file list**, off by default. With it on,
  looking up a magnet link also asks a torrent cache website, alongside the peers, and the first
  to bring the file list wins: a torrent the site keeps shows its files at once instead of after
  the peers' seconds or minutes. DDM takes the site's file only when it is exactly the torrent
  the link names, keeps the link's own trackers, web seeds, peers and file choice, and asks over
  HTTPS only. The site sees the info hash and your IP address, which the switch's tooltip and
  [Torrents and your security](docs/torrent-security.md#torrent-cache-websites) say; turned off,
  nothing is sent, at once.

### The window

- **The window no longer waits for Windows to start a thread.** The threads DDM starts while
  its window works (the Library's and its thumbnails', looking up a video your browser asks
  about ahead, a video's title, opening a file or a folder, converting or sending a finished
  download, and other work done beside the window) are now started by a thread of their own.
  Starting a thread waits in Windows, and on one computer that wait lasted more than 8 s: the
  window stopped responding meanwhile (#11).

### Reports

- **A freeze over before its snapshot now shows what held it.** When the window has not answered
  for 4 s, and again at 6 s, DDM takes a snapshot of what it is doing. When the window answered
  again before the freeze's own snapshot (at 8 s) was taken, the report is read from the last of
  these, taken while it still did not answer (#14). Before, such reports showed only the window
  waiting for its next event.
- **A report too long for GitHub's form keeps the newest lines of DDM's log**, the ones from just
  before the problem, along with the frozen or crashed thread's stack and the system's details.
  The other threads and the list of modules stay in the report's file, to drag into the form.
  Before, the form kept the log's oldest lines, from hours earlier.

## [2.4.3] - 2026-12-13

### Videos

- **The film first, not the adverts around it:** on a page that loads several videos (adverts, a
  trailer or a preview, and the film), DDM now tells the main one apart the same way on every
  site: the longest (a file whose length isn't known counts by its size), with short clips and
  muted looping previews last. **Download all videos and audio with DDM** lists it first in the
  Link grabber, the page's other files in their order and its clips at the end. The toolbar
  button's video item, **Download with DDM** on a player, and the button over a player that
  hasn't said its length yet send the page's main stream, no longer the first one it loaded (a
  pre-roll advert's).

## [2.4.2] - 2026-12-13

### Torrents

- **Torrents can be another app's, with two switches:** **Torrent settings** has a new switch,
  **Take .torrent files from the browser, and copied magnet links** (it is `TORRENT` in
  **Options → File types**). Untick it and **Open magnet links and .torrent files with Dannex
  Download Manager**, and your browser keeps its `.torrent` files, copied magnet links are left
  alone, and both open with your own torrent app.
- **The open-with switch says what Windows does:** when the setup made DDM open magnet links and
  `.torrent` files, **Torrent settings** now shows that switch ticked, so unticking it gives them
  back. Before, it showed unticked and unticking did nothing. Where Windows itself was told to use
  DDM, unticking opens **Default apps**, where you choose your torrent app.

## [2.4.1] - 2026-12-09

### Videos

- **Every quality, with sound, from the first click:** on Windows, the video tools now come
  inside the setup and the zips, so nothing has to be downloaded before the first video, offline
  too. In 2.4.0, when those downloads were turned away, YouTube offered only 360p and Facebook's
  videos came without sound.
- **No more depending on GitHub's limit:** DDM, its video tools and the Dannex Player look for
  updates on the release pages themselves, which have no limit, instead of GitHub's API, which
  answers 60 questions an hour for everyone sharing an internet address (a whole mobile network
  can use them up). The Android app does the same.
- **Never a shorter list without a word:** while the tool that joins picture and sound is still
  coming, the browser's quality menu opens **Download video from a page**, which says it is
  getting ready and lists every quality once the tool is there, and DDM tries to get it at once.
- **Smaller updates:** **Update now** takes a download without the video tools when your copy
  already has them (an update keeps them).

## [2.4.0] - 2026-12-06

### Videos

- **Videos start downloading at once:** DDM now chooses the formats of the quality you picked
  itself, from the page it already read, instead of starting another program for it (6 to 8 s on
  a typical PC). With the quality menu's look-up at hand, the first bytes come within a few
  hundred milliseconds of the pick.
- **A picture and its sound are joined by DDM** as soon as both are in, when nothing more is asked
  (no subtitles, no conversion): one step fewer before the file is ready. A video of one file is
  ready the moment its last byte arrives.
- **No more minutes of "Connecting...":** a media server that takes the connection and then sends
  nothing (a provider's video cache that hangs) is left within 2 s for another server the site
  lists for the same video when that one answers; one that goes quiet midway, after 8 s, keeping
  what came. Then a fresh address is asked for; if nothing sends anything the download stops and
  says why. When the network itself is gone, the video waits for it to come back instead.
- **Media servers are checked beside the download**, not before it: a server that answers costs
  the start nothing, and one that can't be reached still moves the download to another.
- **Every quality in the menu downloads:** a quality the servers this computer reaches don't offer
  falls back to the nearest one below it again (it could fail instead).
- The progress window says **Getting the video's address...** until a video's first connection,
  and DDM's log records each step of a video's start with its time.

### Video streams

- **Streams the browser plays by itself are caught as streams:** a video whose playlist the
  browser's own player plays, at an address with no `.m3u8` and served as a plain file, was
  offered as a file (**TS**) and downloaded as a few KB of text that never finished. DDM's button
  now sends it as the stream it is: its length shown, its pieces downloaded at once, named after
  the page's title.
- **A stream's address added as a file becomes a video:** an address that answers with a video
  stream's playlist (from Add URL, the clipboard or the browser) is downloaded as the video,
  in its best quality, instead of saving the playlist.
- **One stream, as TS or as MP4:** a stream with no qualities to choose from is offered in the
  menu of DDM's button both as the TS file it is and as an MP4 file (the same pieces put in an
  MP4 once they are downloaded, nothing encoded again), each named after the page's title with
  the video's length. A stream of one fMP4 quality is offered as the MP4 file it is, with its
  length, rather than as a quality.
- **Download all:** on a page that played several videos, the menu of DDM's button offers
  **Download all N videos**. Each one is downloaded at once, without a window, named after the
  page's title (the second and later ones numbered).
- **Streams from servers that let any site read them:** the button read a stream's playlists in
  the page with the page's cookies, which such a server refuses. It then knew neither the
  video's length nor which playlists belong together, and counted each quality as a video of
  its own. It now reads them as the page's player does.
- **The right video of a page with several players:** the button over a player that plays from
  the page's script is matched to its stream by the video's length; a stream's master playlist
  and its quality's playlist are as long, so the page's first stream was taken instead. A player
  that hasn't said its length yet shows the playlist's, and nothing is guessed ahead for it.
- **Checked on our own test players:** every kind of web player (a file, HLS, HLS live, locked
  with a key, fMP4, DASH, players in frames and in hidden parts of a page, a service worker,
  addresses with no extension), each page's video on another site, in Chrome, Brave and
  Firefox. See [Players checked](docs/players-checked.md).

### Browser extension

- **The quality menu is instant:** the qualities the page's own player knows show the moment the
  menu opens, without waiting for DDM's look-up; DDM's own list takes their place when it comes.
  One bad or protected format no longer hides the rest, and a live stream shows its qualities
  (without sizes).
- **A click on a quality starts at once:** picked before DDM listed its own, the quality goes to
  DDM straight away and Download File Info opens at once, saying it is getting the video's
  address, then fills in the quality, size and name.
- **One look-up per video:** pointing at the button, the menu opening and the click now share the
  same look-up for five minutes (same window and container), instead of asking again.
- **Rows that read like a file:** each row shows the video's title, then what the file is ("MP4
  file, quality 1080p", "M4A file, original audio", "MP3 file, 320 kbps", or a single-quality
  stream's type and length).
- **Real file names:** a video found in the browser is named after its real title (the player's,
  the page's or its heading), never a bare number such as `1459196862990387.mp4`, a server's word
  such as "videoplayback" or "master", or a page title that is only the site's name ("(3)
  Facebook"). A video in an embedded player is named after the page it is on.
- **Firefox for Android:** the extension says plainly that DDM runs on Windows, Linux and macOS,
  and offers Dannex for Android instead, on its status and options pages and its button. No
  broken buttons over videos there.

### Posts shared from the phone

- **Facebook share links work.** A post shared from Facebook's app (`facebook.com/share/…`) is
  followed to the post itself in about a second, as a browser is led there; Facebook answered
  DDM's way of asking with an error, so its photos were never looked for and the post often
  came to nothing. Instagram's share links are followed too.
- **The first photos or videos come at once.** The photos and the videos of a post are looked
  for together, and whichever is found first is added straight away, the rest joining them in
  the same folder; the phone shows what was found as soon as it is, then the whole post.
- **A post only people signed in can see says so,** in plain words, instead of "couldn't be
  read" (Facebook's age-restricted and private posts). Signed in to that site in the browser
  chosen in Options → Sites Logins, or with your own cookies for it there, DDM gets in.
- **Files named after the post or video.** A Facebook video shared from the phone takes its real
  title (its words, without "141K views · 12K reactions" or the page's name), never its number;
  without words, who posted it and the day. A post's photos are named after the post, numbered
  "-1", "-2"; an album's "Photos" is no name.
- **A calmer Phones page.** Each part under a clear heading with its count; every file in a row
  of its own (its icon, its name over how it is going, the phone, the size and the time in even
  columns, its buttons lined up at the end); the paired phones in a card, a dot telling which is
  here; an empty part says how to fill it, and Pair a phone... is a button there.

### Dannex for Android

- **Settings, rebuilt.** A search over every setting at the top (case and accents don't matter,
  "wifi" finds Wi-Fi only), then eleven groups, each showing what its main settings are now.
  Inside a group, the settings you'll rarely need wait under **Advanced**. A setting that depends
  on another is dimmed until it applies, so nothing moves under your finger. Settings from 2.3
  carry over as they were.
- **Downloads land where you want them:** in Download/Dannex, in the phone's Movies, Music,
  Pictures and Documents by kind, or in a folder you pick for each kind (a memory card too).
  Download/Dannex stays the default, so an updated phone saves where it did. A name already
  taken is asked about (keep both, replace, skip), or handled as you set. **Ask where to save
  each time** holds for links shared from other apps too.
  A finished file **moves** to another folder from its details, copied whole before the old one
  goes.
- **A full phone says so.** The download waits until there is room again, keeping what it has;
  how much space to keep free is a setting.
- **Every rule is yours, and the list says which one holds a download:** Wi-Fi only, while
  roaming, big files wait for the charger, the schedule's days, a lower speed limit in set
  hours, how many times a failed download is tried again and how long between tries.
- **Files your computers send** are saved at once or wait for Save (always, or above a size you
  choose), into a folder of their own if you like.
- **Torrents:** their own folder, and a torrent can move to another one while it goes on;
  download and upload limits; keep sharing when complete, up to a ratio or a time and on mobile
  data only if you allow it; the port, encryption, DHT, and pieces in order so a video plays
  sooner.
- **Player:** the speed a video starts at, how far a skip goes, the subtitles' size and colour
  on a box or outlined, and the sound and subtitle languages chosen first.
- **Notifications** chosen kind by kind (progress, done, received, failed), sound and vibration
  on their own; **Appearance:** five accents, compact rows, motion as the phone says or always
  reduced, and the app's own language.
- **Privacy and data:** how long finished downloads stay in the list, clear them, clear
  temporary files, export and import your settings, reset with Undo, and a report for support
  with web addresses, file names, keys and e-mail addresses taken out.
- **Swipe a download:** toward the end to pause or resume it, toward the start to take it off
  the list, with **Undo** (its file stays). Pull down on Computers or the Player tab to ask the
  computers again. A tick under your finger when a swipe passes its point, and bigger targets
  for the filters. On Android 14 and later the back gesture shows where it goes: the screen
  shrinks away with your finger, the one below showing through.

### Phone player

- **The player turns with the phone:** it no longer turns sideways by itself for a wide video,
  and the phone's auto-rotate and rotation lock decide, as in any other app. Leaving the player
  returns to the app as you hold it, with nothing jumping.
- **Rotate holds a turn, and lets it go:** one tap turns the player and holds it there (its icon
  shows a locked screen); a second tap lets it turn with the phone again. A note over the picture
  says which: **Held in landscape**, **Held in portrait** or **Turns with the phone**.
- **Wide videos open in landscape** (Settings → Player, off): turns the player sideways once
  when a wide video starts, as before, for those who like it.

### Torrent search on the phone

- **Answers sooner as you type:** each new letter drops the search still under way, on the phone
  and on the computer, so the words you see are the ones searched; the computer answers a
  phone's searches one at a time, the newest first, and the phone asks a little sooner after
  you stop typing.
- **Never waiting for good:** a search is answered or given up within 10 seconds; a computer that
  is busy or out of reach is asked again by itself for 20 seconds at most (the way to it looked
  at again first), then the phone says it doesn't answer, with **Try again**.
- **A magnet link's lookup stops** as soon as you type other words: its torrent no longer
  replaces the newer results, and the next page never loads over new words.
- **A quarter of the bytes:** a page of results reaches the phone compressed, about 3 KB
  instead of 14, quicker through a slow network or from anywhere.
- **Straight to the computer, at home and away:** the computer tells the phone where it is found
  (its relay and its direct addresses), and the phone dials that whole address: on the same
  network it goes straight there from the first packet instead of through a relay half a second
  away, and from anywhere it no longer needs the address lookup on the internet, which some
  networks can't reach for hours. At home, when the computer's address changed, the phone tries
  its new ones and looks for it on the network even while the relay still works, and moves back
  to it.
- **A quieter log:** the failed tries to publish the computer's address on the internet are no
  longer written every few seconds.

### Torrents

- **No false speed while a torrent checks its files.** A torrent reading the files already on
  the disk showed that reading as its download speed (tens of MB/s with nothing downloaded),
  then fell to nothing. The speed now counts only what comes from peers.
- **Transfer rate shows the bytes arriving:** a torrent's speed is what comes from its peers and
  web seeds, not how fast checked pieces add up, so it no longer reads 0 while a big torrent's
  first pieces arrive, nor jumps as each one is checked. Downloaded still counts checked pieces.
- **Internet Archive torrents download from a plain magnet link:** a magnet link with only a hash
  and a name (as torrent search gives it) to an Internet Archive item now gets the Archive's own
  web seed and trackers. Such a torrent sat at 0 bytes before. Torrents already in the list get
  them at DDM's next start.
- **Internet Archive magnet links show their files in seconds:** DDM asks the Archive for the
  item's own torrent alongside the peers (at once when the link names the Archive's trackers or
  web seed), instead of waiting half a minute or more for slow peers.
- **A file that changed on a web seed no longer holds a torrent up:** DDM checks each piece a web
  seed sends and stops asking it for pieces it has otherwise (the Internet Archive updates some of
  its files after making a torrent), instead of asking for them again and again; the rest of the
  torrent comes at full speed. A web seed that fails gives its place to the torrent's next one.
- **Web seeds come back quickly:** a web server that failed for a moment is asked again within a
  minute (it could wait 10 minutes), and one that was sending pieces after 2 seconds. DDM's log
  says why a web seed failed.
- **uTP keeps working on Windows after a peer goes away:** one peer that was gone could stop every
  uTP connection until DDM restarted ("dispatcher dead" in the log); peers now stay reachable
  over uTP.

### Torrent search

- **Number boxes take what you type.** A box already holding its largest number (the search's
  speed limit at 1024) ignored the next key, which read as "can't edit". Every key shows now; a
  number out of range turns the box red with its range under it ("From 4 to 8,192"), and it comes
  back into range when you leave the box. Every number box in DDM works the same (Options,
  Scheduler, Speed Limiter).
- **A clearer settings page:** four cards (Status, Limits, Index, Also search), side by side in a
  wide window and one under another in a narrow one, with shorter texts, how full the index is
  as a bar, and every count with its thousands separator (221,261, not 221261).
- **The speed limit goes up to 8 MB/s** (it stopped at 1 MB/s), and "Use up to 4 times as much
  while the line is idle" works at any limit (it did nothing at 1 MB/s). The most a day can cost
  counts that growth.
- **The speed in the search's status line says what it is:** "Using 75 KB/s of 1.0 MB/s", the
  look for torrents' own traffic of its share (it showed a bare speed, which read as a download's).
- **A search never waits for an older one:** one still running when the next letter is typed
  stops where it is, and counting the index or the look for torrents' own questions never hold
  a search up (with a million torrents, counting them from the disk took 3 s, every few
  seconds, and a search typed meanwhile waited for it).
- **More torrents an hour for the same traffic:** a lookup no longer waits a whole 3 s on a node
  that doesn't answer (a third don't); after a second it asks the next one beside it, as other
  DHT clients do. Measured over the same 8 minutes: 199 torrents instead of 172, about the same
  bytes a torrent, the same number of questions a lookup.
- **Waiting looks like the phone app's:** the rows to come with one soft light crossing them,
  then resting, on the phone's timing and curve (still with Windows' animation effects off).
  Find subtitles shows them too while it asks the sites, not an empty list. The small turning
  ring everywhere in DDM is the phone's comet now: an amber head with a fading tail, once round
  every 1.8 s. A wait under 0.2 s shows nothing, as on the phone.
- **The first letters typed answer at once.** With a million torrents, one or two letters took
  220 to 290 ms ("r", "ra", "raka v"), as every word starting so was read; now about 9 ms, as a
  whole word does. They're matched against the other words' results, or, typed alone, against
  the most seen names.
- **Searches from your phone and from DDM no longer wait for each other,** nor for a torrent's
  details: a quick search asked during a slow one answered in 23 ms, or 310 ms behind a single
  letter; now in about 1 ms. **The phone's next pages cost nothing:** they come from the first
  page's results (each took a whole search again, 8 to 14 ms), and every page is from the same
  answer, so none repeats or skips a result while the index grows.
- **A phone's search no longer waits for DDM's hidden window** to take it (up to 0.1 s on Linux
  and macOS).

### Sites Logins

- **Your own cookies for a site:** in Options → Sites Logins, a site can sign in by cookies
  instead of a password: import a `cookies.txt` file exported from your browser, paste a Cookie
  header, or both. Handy where the browser locks its cookies (Chrome, Edge and Brave on Windows).
  They are kept like the passwords, shown masked with how many there are and until when, and
  removed with the site.
- DDM sends them only where they belong (the cookie's own site, path and HTTPS rule), for
  downloads, video downloads and refreshing a download's address. Cookies your browser hands
  over with a download still win.

### Library

- **The Library no longer waits minutes on a computer short of memory.** Its thread lowers its
  priority only while it reads files, and no longer copies where you left each video for every
  update: a pass with no files at all took almost 6 minutes on a computer that had run out of
  memory, waiting for Windows to bring that memory back from the disk at the lowest priority.
- **A slow folder can't hold the Library up:** each pass reads files for 20 s at most and leaves
  the rest for the next pass, moments later, and what came in while one was slow is taken
  together. A pass longer than 3 s says in DDM's log where its time went.
- **Thumbnails wait while the computer is short of memory** and are made a minute later, instead
  of a file being marked as unreadable for good when the thumbnail's program couldn't start.

### Reports

- **Freeze and crash reports say when the computer was out of memory.** Each notes the memory at
  that moment (how much was in use and free, how much programs had asked for against what the
  memory and page file can hold, DDM's own share). When the computer had run out, the report and
  its window say so first, in plain words: most likely not a bug in DDM, and closing other
  programs helps.
- **DDM stopped at once by Windows gets its report window too.** A program whose request for
  memory fails is stopped on the spot, without a word; DDM's report window now opens for that and
  says whether the computer was out of memory (only a file was kept before).
- **A failed read from the disk** (a drive that stopped answering) is named as the disk's, not
  DDM's.
- **DDM eases off when memory is very low:** where a task couldn't get a thread of its own, DDM
  now carries on without it, trying again later, instead of closing. Work done beside the
  window (reading and removing files, searches, the player's files, the system's settings)
  runs on a thread DDM keeps for this when no new one can be had, instead of DDM closing.

## [2.3.0] - 2026-12-05

### eD2k links

- **DDM downloads eD2k links** (`ed2k://|file|…|/`, eMule's) as it downloads any address: from
  Add URL, the clipboard, a drop, the browser's **Download with DDM**, the command line (`/d`)
  and `dannexdownloadmanager-cli get`.
  Each part is checked as it arrives and the whole file at the end; a stopped download goes on
  from where it was. The list says what it waits for: **Searching...**, or **Queued #12** in
  other clients' queues.
- **Options → eD2k:** the servers (typed, or a server list's, with **Update**), the port, incoming
  connections and the upload limit. A server's or a server list's link adds its servers there.
  DDM comes with no servers: add one you trust.
- **DDM can open eD2k links** clicked anywhere, when you ask (off by default), as it does magnet
  links. See [eD2k links](docs/ed2k.md).

### Browser extension

- **Off means off:** the toolbar button's off now also takes away the buttons over videos and
  sound players, at once in every open tab, not only the downloads.
- **Quieter quality menu:** "joined" shows only where it tells one quality from another (on
  YouTube nearly every quality is joined, and the tag said nothing).
- **The button over videos, your way:** Options → General → Download panels has **Button size**
  (small, normal, large) and **Button look** (like the system, light, dark); its menus follow.
- **Videos and files behind a site's sign-in token:** DDM now asks with what your browser's own
  request carried: the cookies exactly as sent (also those a site keeps only for a frame in
  another site's page), the page's origin, the token a site's script adds, a player's posted
  form. Only to the server they were sent to; kept in the browser's memory for ten minutes at
  most, never saved, forgotten when the tab closes.
- **Playlists a site answers only once:** the extension reads them again in the player's own
  frame, from what the browser just got, and hands them to DDM with the stream, so such a video
  still downloads.
- **More players found:** a player whose page's service worker loads its stream, and a player in
  an inline frame or a `blob:` frame, get the button with their stream.
- **The button over videos shows sooner:** from the moment the page starts, without waiting for
  the rest of it, and over a smaller player (from 128 × 72) once its stream is known.
- **Alt and Ctrl+Alt count for buttons too:** a download that a button, a form or a page's
  script starts follows the keys you hold as you press it, as a link's does.
- **A page your browser prepares in the background** no longer replaces what the visible page's
  players loaded.
- **The browser talks to DDM over one open line:** buttons and downloads answer faster, and a
  change in Options reaches the pages you have open at once.
- **A sign-in that ran out mid-download:** Refresh download address asks the browser the download
  came from for its cookies for the site now, and goes on with the same link when that's all it
  needed.
- **Social posts, from the page's own data:** on Facebook, Instagram, TikTok, X, SoundCloud and
  Vimeo, the extension reads a copy of the answers the page gets from the site itself (JSON only,
  2 MB at most, the page's own left as it was) and keeps the files and streams they name in the
  browser's memory. Your click on the button over a post's video hands them to DDM beside its own
  lookup: the menu offers the post's files at once, DDM reads the stream they name while it looks
  the post up, and **Download a post** uses them when neither helper finds the video. Not on sites
  where you turned the button off; nothing is sent before you click.
- **"Whole playlist…"** shows in the quality menu only on a YouTube video played from a playlist,
  no longer in every menu.
- **YouTube without guesswork:** the watch page's visitor data, sign-in state, player version and
  the tokens its requests carry go with DDM's lookup of that video only, kept in memory and never
  written to a command line or a file. The lookup starts as soon as the player starts loading,
  not when you point at it. A video YouTube offers only through its own streaming (SABR) is said
  so plainly when DDM can't download it.

### Windows like IDM's

- **Preview a ZIP before it downloads:** **Download File Info** has a **Preview** button under the
  size that lists the archive's files, their sizes and dates, read from the end of the archive
  in a moment. A server that only sends whole files says so.
- **Duplicate download link, clearer:** the address in a box of its own, which download it
  already is, and **Remember my choice** so the question isn't asked again (**Options →
  Downloads** changes it).
- **Download complete** keeps the file's name in sight in a long path or address, and its buttons
  have Alt keys.
- **Download complete stays on top** until you close it, as IDM's does, without taking your
  typing; questions and messages too. Download File Info is on top for its first five seconds.
- **Every download link you click opens its own Download File Info,** as IDM's do: a second
  link clicked while the first's window is open no longer waits, unseen, behind it. The new
  window opens a little down and to the right of the first; answer them in any order (up to
  eight open at once, more wait their turn).
- **A link added again no longer makes "name (1)" by default:** the duplicate question starts on
  "Show the finished file, or resume the unfinished one", as IDM's does, and shows the address.

### Drawing

- **A busy computer no longer switches DDM to OpenGL for good:** when other programs keep the
  processors busy as DDM starts, its first frame is waited for longer (up to a minute) instead of
  Direct3D being taken for broken.
- **A freeze inside the graphics driver says so:** when the window stops answering, or DDM
  crashes, inside the graphics card's driver (a night left open, the display waking), the report
  now names the driver, says it is most likely not a bug in DDM and suggests a newer driver.
  Before, it was filed under a part of DDM that only passes Windows' messages on.
- **Lighter while hidden in the notification area:** DDM no longer builds its main window there
  every second, and draws nothing at all (on Windows and on Linux with X11 it drew an empty window, unseen,
  every second): about a fifth of the work while it waits, and the graphics card left alone. A
  window shown again appears with its content at once.

### Faster, and showing what's coming

- **Every action measured:** each window, a new download's row, the browser's questions, the
  Library with 5,000 files, torrent search and the start were timed from the click to what they
  show, and the slow ones made faster.
- **The Library opens faster with thousands of files:** their headers and sizes are read on
  several threads at once (5,000 files: from 1.5 s to a fraction of it).
- **Torrent search answers as you type:** the index on your computer is asked at each key; the
  indexers and the Archive are asked once the typing rests.
- **The language window opens at once:** the fonts of the other scripts (Chinese, Japanese,
  Korean, Indian and others: 75 MB) are read beside it, and their names fade in when they are.
- **The Link grabber opens twice as fast with thousands of links:** a file's type is worked out
  once, not again at each frame, and the rows out of view are no longer drawn (5,000 links: from
  about 280 ms to about 130).
- **The download list is saved without holding the window:** with thousands of downloads, writing
  the list no longer takes a moment from the window each time something changes.
- **The browser's buttons answer as fast with thousands of downloads:** the part of DDM that
  answers the browser reads the download list only up to the settings it needs, not every
  download in it.
- **Loading shows what's coming:** while a video's qualities or a post's photos and videos are
  looked up, torrent search and its details, a torrent's files, the Library and its thumbnails
  and the player starting show the shape of what will be there, with a calm sheen across it,
  instead of a blank; nothing shows for waits too short to notice. Pairing codes show the time
  they have left, joining another computer shows that it is on its way, and sending to a phone
  and receiving from one show their progress gliding. With Windows' **Animation effects** off
  (Settings → Accessibility → Visual effects), or less motion asked for on Linux and macOS, they
  keep still.

### Drop target

- **Doesn't shake when dragged:** it was put back where it had been a moment earlier while
  Windows moved it.
- **More in its right-click menu:** Stop All, the Speed Limiter and Exit, beside Show DDM, Add new
  download and Hide; and a **Size**: small, medium or large.

### Library

- **Songs are Music, whatever their file:** DDM reads the start of each MP4, M4A, MOV, MKV and
  WebM file, so a video site's "audio only" download saved as `.webm` or `.mp4` is a song, not a
  movie. Short clips that aren't films are **Videos**; films stay **Movies**, episodes **Series**.
- **One All view with a filter:** every video and song once, with a drop-down of All, Movies,
  Series, Music, Videos and Podcasts (each with how many), an order (newest, by name, longest,
  biggest), a search box, and a show's episodes or an album's songs on one tile.

### Dannex for Android

- **Files sent from the computer arrive once:** a file sent with **Send to → Phone** was sometimes
  saved twice on the phone, and a link sent to it could be downloaded again. Each is now taken
  once, even when the phone hears of it twice or the computer didn't hear that it arrived. DDM on
  the computer no longer offers the phone app the same file twice either, so phones with the
  previous app get it once too.
- **Nothing on screen jumps:** ticking downloads to delete them no longer moves the list (the
  title stays where it was, and the selection's buttons take the tab bar's place smoothly).
  While you select, rows keep their place: a download that finishes or arrives waits until you're
  done. Rows keep their height as their speed and time left change, notices above the list slide
  in instead of pushing it, a computer that misses one answer doesn't flash its offline card, and
  ticking a torrent's files, typing a link to add, or sharing to DDM no longer makes things hop.
- **A new look, DDM's own:** the app leaves the stock phone look for DDM's world, the one of its
  icon and the website: a night sky (deep indigo in the dark theme, a pale page with night bands
  in the light one), screen titles in a bold condensed face, and the comet that moves. A
  download's progress is a comet crossing its bar, faster as the download goes faster; a file
  that finishes, arrives or reaches your computer gets a small spark; empty screens show a small
  night scene; lists that load show the shape of what is coming instead of a blank. Light and
  dark, large text and right to left; Android's "Remove animations" stops the motion.
- **The Phone tab's Now panel:** the speed large, how much is left and for how long, everything
  unfinished as one comet, and Pause all or Resume all. Downloads are grouped by the day they were
  added; each shows its speed and time left at the end of its line, and who sent it.
- **Computers say where they stand, and the fix:** Connected, **Away since 15:42**, or **Not
  reached since pairing**; while connected their speed, downloads and free space at a glance;
  while away, why and what to do (join its Wi-Fi, try again, pair again).
- **Sending to a computer, as one clear flow:** a computer that is away is said before anything
  goes, with **Send when it's back** or Cancel. Each file shows its way: Waiting for Studio PC,
  Sending, Delivered, **Saved on Studio PC in Downloads**, or why it failed with Retry; it can be
  paused, sent to another computer instead, or cancelled. One notification when it goes, one when
  it lands.
- **When the computer asks first, the phone says so:** for a very large file (or one that would
  nearly fill its drive) the file shows **Waiting for Studio PC to say yes** instead of failing
  and trying again; the moment they say yes it goes, and if they say no it shows **Studio PC said
  no** and the file stays on the phone, never sent again by itself.
- **Every file is checked:** the phone sends each file's fingerprint (SHA-256) with it, read
  while a shared file is copied or once before it goes, and the computer checks the whole file
  against it. A file that arrives damaged is sent again from the start once ("Sending again"),
  and a second time stops with the reason instead of trying forever.
- **Folders as folders, several files as one:** a folder you send arrives on the computer with
  its folders inside it, and several files sent at once (picked, shared, or a folder) go together:
  the computer shows "3 of 12 files", and the phone's list shows them under the folder's name (or
  "12 files") with **3 of 12 files sent to Studio PC**.
- **Sharing to DDM:** several shared files show as a list, each ticked, and **Send all**; a
  computer that is away is said before sending, even when it is the one remembered.
- **A shared post says what came of it:** after you share a post to a computer, the share sheet
  shows it looking for the photos and videos, then **Downloading 4 photos and 1 video on Studio
  PC**, or **Nothing to save in this post** with the reason in plain words, **Try again** and
  **Open post**. Close the sheet and a notification says it instead, with the same two buttons.
  Needs DDM 2.3 on the computer; with an older one the post is sent as before.
- **First start:** the app offers to pair with your computer (scan its QR code) or to skip; skipped,
  a card on the Phone tab brings pairing back until it's done or hidden. Pairing done is a moment
  of its own.
- **The Player tab** shows what you were watching as posters to continue.
- **Every wait is drawn, never a blank or a frozen screen:** a search shows **Asking Studio PC…**
  over the shape of the results to come; new words keep the results shown, with the comet along
  the search box, until the new ones arrive; a computer that doesn't answer for a moment is asked
  again by itself, the comet going round it, instead of flickering between waiting and failed.
  Pairing shows its steps (Reaching, Checking, Pairing) on a line while the comet circles the
  computer, and a failure says at which step. A search result, a torrent's page, the Player tab
  and the lists show the shape of what is coming while they load, and nothing flashes when they
  load quickly; a computer being reached sends a ring out from its dot; a file checked before it
  goes fills its bar; a computer's video starting in the player shows the comet round the middle
  and which computer it comes from; a shared post says what is being done with it. The app opens
  on the colour it draws in. Android's "Remove animations" keeps the shapes and stops the motion.
- **A torrent added from a search** no longer shows "not in the list" for a moment before its page.
- **Search says what happens:** which computer is searched; search off there, **Ask it to turn
  it on** (the computer asks you on its screen) or the exact steps; an index still growing, how
  many and how fast; a computer away, asked again by itself. Every answer shows something.
- **Old magnet links:** a magnet link with a base32 hash is looked up as one.

### Downloads

- **Redownload replaces the file:** downloading a finished file again replaces it under the same
  name, as in IDM, instead of saving it as "name (1)". The old file stays until the new copy is
  complete, so a redownload that fails or is stopped loses nothing.
- **Faster from busy servers:** a server that turns a request away now and then (busy for a
  moment) no longer passes for one that limits connections, so the download keeps all of them
  (50 MiB from a server refusing every third request: sometimes 7-10 s on 2-3 connections, now
  1.7-2.5 s).
- **Small files started a while after their first answer get all their connections:** with
  Download file info left open, or on a busy computer, what the server had sent meanwhile came
  at once and passed for its speed, and a file from a slow server stayed on one connection (4 MiB
  at 512 KB/s from a server a second slow to answer: 6 s, now 3).
- **Torrents keep their pieces when added again:** Add trackers just after a Recheck, or moving
  a torrent's folder, could bring it back without some of the pieces it had, and a downloaded
  file unticked then was taken out of the folder as if nothing of it had come. What the torrent
  has is now taken from the torrent itself, not from its saved copy, which lags behind.
- **A short torrent file between two others stays when unticked:** a downloaded file lying
  wholly in pieces it shares with its neighbours (none of its own) was taken out of the folder
  when unticked, as if nothing of it had come; it now stays once whole.
- **No freeze on older Intel graphics while a window opens:** DDM makes each window hidden and
  shows it a moment later; drawing it while hidden waited for the screen, and some older
  graphics drivers (Intel HD Graphics 3000) waited there for good, so DDM stopped responding as
  Download complete opened. A hidden window no longer waits for the screen.
### Dannex Player

- **Every button works:** Pause, Play, Previous, Next, Back and Forward 10 s, Mute, Speed, Full
  screen and On top did nothing when clicked (only the seek bar and the volume slider answered). A click now lands every time: right after the video starts, the moment the
  bar comes back, with a long press, at any window size or display scaling. A double click on the
  bar never fills the screen, and the window is never dragged from it.
- **No more floating bar:** seeking with a button, the arrow keys or the wheel showed the player's
  own bar floating over the picture. Now the controls show where it is, and a small note says how
  far it went ("+10 s"); the volume, the speed and the tracks are said the same way.
- **A playlist you can use:** the playlist button (or F8) opens the list of every episode, track
  or file at the right. What plays is marked; click a file to play it, move it up or down, take it
  off the list, or add more files. Where you left an added file is remembered too.
- **Menus that work:** Speed, Subtitles (with Off and Find subtitles...) and Sound track open
  menus of their own; the one in use is ticked. Esc or a click elsewhere closes them.
- **A new look:** a larger Play button, clearer icons that light up under the pointer, the time
  where the pointer is on the seek bar, and a large Play in the picture while paused.

### Videos

- **Save part of a video:** **From** and **To** under the qualities in **Download video** save
  only that part (`1:02:03`, `2:30` or seconds), cut at the nearest keyframes or, with **Exact
  cut (slower)**, exactly at the times. The file name gets the part (`Talk (1m00s-2m30s).mp4`),
  and the window says when a time can't be taken. On the command line: `video-get --section
  1:00-2:30 [--exact-cut]`.
- **Record a live broadcast:** for a broadcast going on now, choose **From the start** (as far
  back as the site keeps it) or **From now**. The progress window shows how long it has been
  recording, and **Stop** keeps what came as a file that plays. On the command line:
  `--live-from-start`, and Ctrl+C keeps the recording.
- **Every photo and video in a post:** paste or share the link to a Facebook, Instagram, X,
  TikTok, Reddit, Pinterest, Tumblr or Bluesky post, and DDM saves what is in it. Several items
  open **Download a post**, every one ticked with its kind and size, and go into a folder named
  after the post, each file named after it ("Night Sky Club - Full moon (2 of 5).jpg"); one
  video opens the video window as usual, one photo Download File Info. Share links
  (`facebook.com/share/…`, `vm.tiktok.com/…`) are followed first. A post that needs signing in
  says so, and how. On the command line: `post-info` and `post-get`.
- **A post shared from your phone:** send it to your computer and every photo and video in it
  is saved there, its videos in the quality you chose. The phone is told what came of it: **4
  photos and 1 video** downloading on Studio PC, or that there is nothing to save and why (only
  people signed in see it, and where to fix that on the computer; it was deleted; it holds no
  photo or video; the site turned DDM away for now; the site was too slow), with **Try again** and
  **Open post**. Before, a post with nothing to save looked sent and then nothing happened.
- **Everything says DDM:** the windows, a download's log and its errors no longer name the
  programs DDM uses behind the scenes for video pages, galleries and conversions. **Helpers**
  lists them by what they do (**Videos from pages**, **Joining and converting**, **Galleries**),
  File Properties shows a video's site alone, and their own messages come in DDM's words, without
  their web pages or command-line options. The help pages and the website say DDM too, and the
  command line installs them with `install-video-helper`, `install-join-helper` and
  `install-gallery-helper` (the old names still work). On Linux and macOS, the notes that say
  which free package to install still name it.

### Remote

- **Programs made for aria2:** AriaNg and aria2's browser add-ons send their downloads to DDM and
  show its list, as they would aria2's: add, pause, resume and remove, over HTTP or a WebSocket,
  with aria2's secret. Off by default, on this computer only unless you allow the local network
  (**Options → Remote → aria2 programs...**). Web pages can't use it behind your back.

### Torrent search

- **Finds far more, politely:** while it looks, DDM's DHT node answers other nodes as any
  BitTorrent client's does, so the torrents they ask for and announce reach it as they pass; eight
  nodes are asked at once, those that track the most torrents first; torrents announced to it are
  fetched straight from their peer; a torrent no peer gave is tried again later, a peer that
  can't be reached isn't asked again for half an hour. One node, its own id, within the share
  you set, never more than 60 answers a second.
- **More while the line is idle:** with no download for two minutes, its share grows step by
  step to four times the one set, and falls back the moment a download starts (Settings: on).
  The torrents fetched at once follow the share, so all of it is used: on a slow line, about
  1,600 torrents an hour while idle, where 2.2 found about 550.
- **Millions in little room:** under 400 bytes a torrent instead of about 3,100 (a million
  torrents in some 394 MB): each keeps its first files' names, and the whole list comes from its
  peers when you open it. The index's room is 256 MB at first; Settings says what it holds and
  how many more fit, and dead and stale torrents make room first. An index from 2.2 is moved to
  the new form at its first start.
- **Answers in milliseconds:** a search of a million torrents takes 1 to 30 ms, where a common
  word took 300 ms at 200,000.
- **States that explain themselves:** off, it says what the index holds and has **Turn on**;
  growing, how many so far and how many an hour, with **Look for more**; nothing found, what to
  try (fewer words, **Show everything** when filters hide results) and what the other sources
  said.
- **Details at a glance:** Add torrent, Watch now and the magnet link at the top; the quality,
  source, codec, HDR, languages and episode read from the name; seeds in colour with how fresh
  they are; the files as a tree with each folder's size.
- **Your own sources, if you like:** Torznab indexers you run (Jackett, Prowlarr: the feed's
  address and API key, the key kept in the system's keychain) and the Internet Archive's legal
  torrents, asked beside the index and marked in the results. Both off until you add them.

### Videos and music

- **Songs whose stream is locked with a key (Boomplay and other music sites):** the browser
  extension now asks for the stream's key the way the page itself does and hands it to DDM with
  your choice, so a key server that answers only the page (its sign-in, its robot check, a link
  that works once) no longer stops the download with "the key: the server answered 403".
- **Each request gets the cookies your browser keeps for its own site:** a stream's key on the
  site's server gets the site's session, its pieces on another server get that server's, as the
  browser sends them.
- **A song on a player bar is named by its own title:** when the player doesn't say what it plays,
  the bar's link to the song names it, never the artist's or the list's page.
- **Progress never stops at 99.90% while bytes still come:** a stream's size grows with what is
  left of it, so the bar and the time left stay honest to the end.
- A key that is still refused is said once, in plain words, with what to do, instead of a line per
  piece.
- [Sites checked](docs/sites-checked.md): the public music and video sites DDM is tested on, and
  what each does.

### Your phone and the computer

- **A file from your phone never looks stuck:** its own window, like a download's, names each
  moment: waiting for the phone to start, receiving (how far, how fast, how long left, and whether
  it comes over your local network, directly over the internet or through a relay), checking,
  saved, with Open, Show in folder and Change folder. The tray says when one starts and when it is
  in.
- **When the bytes stop, DDM says why:** "No bytes from Pixel for 40 sec", what is likely (the
  phone's screen off, DDM asleep on it, another network, out of range), what to do, and that it
  goes on by itself when the phone is back: nothing is lost.
- **Phones, in the Categories tree:** your paired phones (here, or away since when), what is
  coming from them, what you sent them, and everything each phone sent, with Open, Show in folder
  and Send back.
- **Sending is a flow:** Send to a phone that is away says so first ("it gets the file when it's
  back") with Send anyway or Cancel, or offers to turn the remote control on. Each file sent shows
  Waiting for the phone, Sending, Delivered and Saved on the phone, with Cancel and Send again.
  Send several files, or a folder as a folder.
- **Safer, deeper transfers:** each file from a phone is checked (SHA-256) and one that came damaged
  is sent again; folders keep their folders; DDM asks before a very large file or one that would
  nearly fill the drive; files can go to a folder per phone.
- **Fixed:** a file from the phone could be refused at its start ("can't be written") while DDM
  kept unfinished files in its own temporary folder and that folder wasn't made yet.

### Options

- **Every option does what it says:** each setting was followed from where you change it to what
  it changes, and these now work fully:
  - **`/p` on the command line** (and the automation API's folder and category) holds when
    Download File Info shows: the file goes to that folder, and the category's own folder stays
    as it was.
  - **A proxy configuration script** that couldn't be fetched at first (DDM starting before the
    network) is asked for again every 30 seconds until it comes, and read again every hour; until
    now downloads used the system's proxy for the whole run. On a busy computer, a script that
    was kept waiting for the processor is no longer cut off as if it ran too long (DDM then took
    the system's proxy instead of the script's).
  - **Accounts (debrid):** when a service didn't say which file hosts it takes (no network at
    start), DDM asks again every two minutes, instead of sending no link through it until Options
    changed.
  - **A server run** (`--headless`) no longer saves its own choices (the remote control on, its
    port and address, no windows) into your Options.
  - **The browser extension** reads your Options from a settings file an editor saved with a
    byte-order mark, as DDM does.
  - **`/f` on the command line** (and the automation API's file name) with Download File Info
    showing: the window still looks the address up and shows the file's size, and keeps the name
    you gave. Until now it showed no size at all.
  - **`dannexdownloadmanager-cli get` and `resume`** download the way the app does: through
    Options' proxy (a configuration script too), DNS, network adapter and User-Agent. Until now
    they went direct, with the system's DNS and the default browser's User-Agent. `--dns` and
    `--adapter` still choose for one download.
- **Automation API, in Options:** **Options → Remote → Automation API: let programs on this
  computer control DDM** turns it on or off at once, as `dannexdownloadmanager-cli api on` and
  `api off` do. When it is off, the command line and AI assistants say where to turn it on.
- **Your own relay server, in Options:** **Options → Remote → Files and reach... → Relay server**
  takes the address of a relay you run (iroh-relay) for reaching this computer from anywhere.
  Empty, iroh's public relays are used, as before. A new address applies when you click OK.

## [2.2.0] - 2026-12-04

### Dannex for Android

- **DDM on your phone:** one app for every Android phone and tablet from Android 6, in One UI 9's
  look. Its own downloads (several connections, resumed after a restart, Wi-Fi only if you like, a
  schedule, folders per kind of file), torrents that play while they download, and Dannex Player
  with gestures, subtitles and picture in picture. A widget, a Quick Settings tile, and updates
  that download by themselves and install with a tap.
- **Your computers, from anywhere:** pair a phone with the QR code in **Options → Remote**, and it
  reaches DDM at home or on mobile data, behind any router, with nothing to set up. Add downloads,
  search torrents, and play the computer's downloads on the phone, even one still downloading.
- **Files both ways:** the phone sends files to the computer (into the download folder, or a
  folder you pick, or asked each time), resumed after a drop. The computer sends files and links
  to a phone, which gets them when it is back.
- **Found at once:** DDM finds your phones and other DDMs on the network by its name (mDNS),
  follows a changed address, and says how each paired device is connected, or why not, with the
  fix.
- **Get the app:** once after this update, a card in the main window's corner shows a QR code
  that installs it (also **Help → Dannex for Android...**).

### Downloads

- **Refresh download address, as IDM and more:** DDM first looks for the new link itself on the
  page the download came from. Else it opens that page in its browser and the download waits:
  the link you click there (or copy, or give Add URL, or send from your phone) takes its place and
  it goes on, with no second download. It's offered right on an expired link's error.
- **A temporary folder of its own, as in IDM:** unfinished downloads wait in DDM's own folder, so
  your folders show only finished files.
- **Never gives up on the network:** after an hour without it, downloads keep trying every two
  minutes and go on at once when it's back. Connections that dropped in a blip, or that a busy
  server turned away, are opened again.
- **Why is it slow?** also names a slow DNS server, a proxy and the Wi-Fi itself, each with its
  fix.
- **Better file names:** a link without a name gets its file type's extension, and a page's title
  loses the site's name ("Artist - Title").
- DDM's questions and **Download complete** no longer float above other programs.

### Videos

- **Streams read by DDM itself:** DDM reads a page player's stream (HLS, DASH) and downloads it
  directly. The button's menu has its qualities at once.
- **Streams that never give up:** the network is waited for, a resume goes on with the stream it
  had, and every failure is said in plain words.
- **"Finishing..."** while a video is joined or made an MP3, not a stuck 99.90%. YouTube's
  machine-translated subtitles are left out, so no video waits for them.
- **Keys for a click's file:** hold a key you choose (Options, or the extension's options) and
  DDM takes only the file a click leads to.
- **YouTube faster, and a third of the size:** a quality takes the video's own file before its
  HLS stream. YouTube's HLS formats (its 1080p "Premium" among them) are two to three times the
  size and come as thousands of small pieces: an hour of 1080p is now about 640 MB, where it
  could be 2 GB, and it comes as one file over several connections.
- **Several subtitles at once:** tick as many languages as you want in **Subtitles**, the
  uploader's and automatic ones together.

### Torrents

- **Torrent search:** torrents DDM finds on the BitTorrent network, kept and searched on your
  computer, results as you type, **Add torrent** or **Watch now** in one click. Off until you turn
  it on, within the speed and disk room you set.
- **Long names in Add torrent:** a wider window, a Name column you can widen, names whole on
  hover, and whether what you ticked fits on the drive. Torrents of tens of thousands of files
  open at once.
- **Your own files stay yours:** a file of yours in a torrent's folder that you didn't tick is
  never written, even where it shares a piece with a file you ticked (on Linux and macOS it
  could get that piece's bytes).
- **uTP**, a magnet link's own peers, web seeds and files; each tracker's seeds and peers, each
  peer's country and speeds; private and BitTorrent v2-only torrents say so.
- **Your choice of torrent app:** DDM opens .torrent files and magnet links only when you choose
  it, and never takes them back from another client.
- **Between your computers:** a torrent asks your paired DDMs first, and LAN Boost also works over
  a cable straight between two computers.

### Dannex Player and the browser

- **Dannex Player for any file:** Open with, the default player, or **Tasks → Play a file**; its
  own controls, and a torrent's start says how many peers it waits for.
- **The extension's button:** one click turns DDM off or on, like IDM's, with no panel in
  between. The page's video and all its links are on its right-click menu.
- **Firefox:** the extension is on addons.mozilla.org: **Add to Firefox** installs it for good,
  and Firefox keeps it updated. DDM's window for adding the extension opens its page.

### Languages

- Every new text in all 86 languages, and the phone app in the same languages.

## [2.1.0] - 2026-11-29

### Watch

- **Dannex Player:** DDM's own player window, made with mpv, plays every video and sound format:
  a torrent while it downloads, or any finished download. Subtitles come in your language first,
  a series' next episode starts at once, and each file goes on from where you left it. The setup
  offers it, ticked; DDM installs it and keeps it up to date (on Linux, your system's mpv).
- **Watch now:** in **Add torrent**, plays the video at once without keeping it. **Keep it** (or
  K in the player) keeps it as a normal download.
- **Library:** a new node in the Categories tree with **Continue watching**, your series by
  season with the next episode ready, movies and music. One click plays from where you stopped.
- **Find subtitles:** **D** in the player, or **Find subtitles…** on a video's right-click,
  finds them in your language, synced to your file when the service knows it, saves them beside
  the video and shows them at once. Series need nothing to set up; films need your own free
  OpenSubtitles key (**Add OpenSubtitles...** in its window).

### Torrents

- **Only the files you tick reach the disk;** a series is picked by season or episode in one
  click, samples and extras left out.
- **Web seeds go on where a server cut them short,** instead of starting the piece over and
  waiting: a torrent from archive.org's servers no longer stalls.
- **Playing never stops a torrent:** a player holding several streams open no longer keeps the
  pieces that arrive from being saved.

### Videos

- **YouTube:** the download button appears before the video plays, and the full quality list
  about a second after you click it. **Whole playlist…** downloads the playlist from a video's
  page; failures say plainly why (private, removed, members only, not in your country).
- **Smaller downloads:** videos take the sound in stereo, not YouTube's 5.1 track at three times
  the size.
- **Subscriptions** (**Tasks → Subscriptions…**): YouTube channels and playlists, podcasts and
  other feeds whose new items download by themselves, never twice.

### Speed

- **LAN Boost:** your computers running DDM share their downloads at home-network speed, checked
  piece by piece. A file one already has comes to the other in seconds, and two downloading the
  same file fetch it from the internet about once. Off until you pair them in **Options → Remote**
  (a six-digit code you compare on both screens).
- **Other servers with the same file help:** DDM finds mirrors of a download (from the server's
  headers, Metalinks and the big mirror networks), proves each has exactly the same file, and
  fetches parts from them too; your cookies and sign-ins never go to them. Up to 7× faster from a
  slow server with mirrors. **Options → Connection** turns it off.
- **Leave room for other apps:** while you're on a call or playing, DDM slows down just enough;
  with the line free, it takes all of it.
- **Metered connections:** on a phone's data or a hotspot, big files wait and go on by themselves
  on another connection.
- **Data plans** (Scheduler → **Data plan**): cheap hours for big files, monthly and daily caps,
  and what you used, by day and by site.
- **Why is it slow?** in a download's right-click menu and progress window: the cause, and a fix
  in one click when there is one.

### Your phone and your files

- **Share from your phone:** **Share → Dannex** in any app sends the link to DDM (Android, after
  installing DDM's certificate once; on iPhone, a two-step Shortcut). Links shared away from home
  wait on the phone until DDM is reachable.
- **Send to your phone:** a finished file shows on the phone's page, ready to save.
- **Convert to:** MP3, M4A, an MP4 for phones or a smaller video, with the graphics card when it
  can. **Send to:** OneDrive, Google Drive, Dropbox, iCloud Drive or a folder. Both can run by
  themselves for a category.

### Safe by default

- Every download is marked with where it came from (Windows' **Mark of the Web**, and macOS' and
  Linux's own), so the system checks it before it runs.
- Each finished file's **SHA-256** in its properties; with your own free VirusTotal key, programs
  and archives are looked up there by it.
- A **warning before opening** a program disguised as a document or a picture.

### Downloading many links

- **Link grabber** is one plain list, as in IDM: each file under its real name and size, looked up
  as it arrives. Only a split archive's parts are grouped; web pages, broken links and duplicates
  are left unticked.

### Setup and updates

- **The setup closes a running DDM by itself** (it saves first), a silent setup too.
- **Updates always finish:** a cut-off download resumes, the proxy is used, the new files go in
  all at once or not at all, and if the setup fails, the old version starts again. The update
  window shows the notes of every version since yours.
- Command line: `get` and `resume` use other servers too; `--one-server` turns that off.

**If you use the phone remote:** DDM now has its own certificate for it, so a phone paired before
shows one certificate warning: accept it once, or install DDM's certificate from the phone's page.

## [2.0.1] - 2026-11-28

- **Play while downloading** no longer closes DDM: it opens the torrent's video or sound in your
  browser's player as it should.
- **Easier to find:** a running torrent's progress window has a **Play while downloading** button,
  and it is the first item when you right-click a torrent with a video or sound file.
- **Updates on Linux (.deb and .rpm):** **Update now** installs the new version itself after your
  system asks for your password, and starts it. It used to hand the file to the system's app
  store, which on Ubuntu opened and installed nothing.

**On Linux with the .deb or .rpm, from 2.0.0 this one time:** if **Update now** opens your app store
and nothing changes, download the 2.0.1 package from https://dannex.kavangi.co.ke/download.html and
open it from your Downloads folder. Later updates install themselves.

## [2.0.0] - 2026-11-28

Dannex Download Manager 2.0.0: a free, open-source download manager for Windows (with Linux and an
experimental macOS version), laid out the way Internet Download Manager users expect, and faster.

### Downloads

- **Fast:** every download comes in several parts at once, each over its own connection, and is
  re-balanced until the last byte. A connection that goes quiet is replaced within seconds, small
  files start at full speed, and a server that turns DDM away is asked again as a browser would.
- **Resumes that hold:** after a crash, a restart, a sleeping computer or a dropped connection, a
  download goes on from where it stopped. When the network comes back, stopped downloads start
  again by themselves; a server that can no longer send parts of a file sends it again whole.
- **Download File Info, the way you know it:** it opens the moment a download is handed over, the
  file starts arriving while you choose where it goes, and it joins the list only once you click
  **Start Download** or **Download Later**; **Cancel** leaves nothing behind.
- **Every connection numbered** in the progress window, however many you allow.
- **Calm when many arrive at once:** a queue's downloads run without opening windows, and downloads
  that finish together share one **Download complete** window.
- **Queues and the Scheduler** start and stop on their own, can wake the computer and turn it off
  when done; **Speed Limiter**, categories with their own folders, and duplicate handling.
- **Metalink files:** open a `.metalink` or `.meta4` file (**Tasks → Open Metalink file...**) or
  address, and pick its files in **Add Metalink**. DDM uses the publisher's mirrors, checks every
  file and fetches again only the parts that fail the check.
- **Virus checking** after each download with the antivirus you choose, and a **temporary folder**
  of your choice. Unfinished pieces are always cleaned up; **Downloads → Clean Up Temporary Files**
  says how much it freed.
- **File missing:** a finished download whose file was moved or deleted says so and offers
  **Redownload** or **Locate...**.

### In your browser

- **The Dannex Download Manager extension**, from the Chrome Web Store for Chrome, Edge, Brave,
  Opera and Vivaldi, and for Firefox, hands your downloads to DDM with their sign-in. One click on
  its toolbar button turns it off or on.
- **The Download video button** over videos, in feeds too (YouTube, TikTok, X and many more): its
  qualities show at once, with the sizes DDM will download, and the sound alone under **Audio**.
  A quality opens **Download File Info** for that file straight away.
- Right-click **Download with DDM** for any link, magnet links included, and **Download all links**,
  images or videos and audio of a page.
- Music and video protected against copying, such as Spotify's, say so plainly instead of failing.

### Video, music, galleries, torrents and sites

- **Videos and music** from thousands of sites, YouTube Music, SoundCloud, Bandcamp and Boomplay
  among them, with playlists, subtitles and the sound alone; **image galleries** too.
- **Torrents and magnet links**, with sequential order, RSS feeds, sharing limits and web seeds.
  **Torrent → Play while downloading** plays a torrent's video or sound in your browser while it
  arrives, and skipping ahead fetches that part first.
- **Link Grabber:** a page's links with their names, sites, sizes and types, sorted by any column,
  filtered by kind with one button each, searched, and grouped so a file linked twice comes once.
- **Site Grabber:** a whole site or part of one, to read offline, in projects you can always come
  back to.

### The app

- **Themes:** **View → Theme → Choose a theme...** shows each theme as a live picture of the window,
  with its own accent colour, icons, text size and row height, and themes can be shared as a file.
- **The notification area** lists what is downloading and how far it has got; its menu pauses or
  resumes everything and sets the speed limit.
- **What's new** shows once after an update, with that version's notes.
- **File Properties** on double-click, **Show progress**, and **Columns...** to show, hide and order
  the list's columns. Minimize keeps DDM on the taskbar; closing it keeps it running in the
  notification area.
- Day and dark mode, 86 languages including right to left, keyboard and screen-reader access, a
  portable version, a phone remote and a server mode.
- **Help → Support DDM** opens Dannex's page on GitHub Sponsors.

### Setup

- The setup speaks your language and asks only what it needs. Everything for videos and music
  installs with it; without a connection, it finishes by itself the next time you're online. At
  the end, one tick adds Dannex Download Manager to your browser.
