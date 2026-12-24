# Link grabber and archives

[← Back to docs index](README.md)

**Link grabber** gathers many links at once in one list, finds each file's real name and size, and lets you tick the ones to download, as IDM's **Download all links** does. DDM can then extract the archives it downloaded (zip, 7z, rar and more), by itself or when you ask.

![Link grabber](images/grabber.webp)

## Where links come from

- **The browser.** Right-click a page for **Download all links with DDM**, or select part of it for **Download selected links with DDM**. The page's referrer and cookies go with each link, and so does the text the page shows for it (its words, or a picture's description), in the **Link text** column.
- **All the browser's open tabs at once.** See [Links from all open tabs](#links-from-all-open-tabs).
- **Tasks → Import → From a text file**, **From an IDM list (.ef2)** and **From the clipboard**. An `.ef2` file brings each download's referrer and cookies, and the file name it gives a download.
- **A web page's address** added to DDM: **Download File Info** says **Web page**, and its **Files...** button lists the files the page links to here.
- Several links, or a `.txt` or `.ef2` list, dropped on the download list.
- **Pasting.** Choose **Tasks → Link grabber...** and press **Ctrl+V**: every web address in the copied text is added.
- **A page's address.** Paste the address of a web page, and DDM reads the page and lists its links, as the browser's **Download all links** does, with the text the page shows for each. It does so for up to 20 pages given together (pasted, dropped or from a list), when [links are looked up](#looking-links-up); the pages they link to are not read (for a whole site there is the [site grabber](site-grabber.md)). A page that makes its links with scripts shows few of them this way: send those from the browser.

- **A folder's address.** A folder of files is read whole, the folders in it too, and its files are listed to tick; **Link text** shows the folder each one is in. This works for:
  - an FTP server's folder (`ftp://ftp.example.org/pub/`);
  - an "Index of" page, the plain list a web server shows for a folder;
  - a Google Drive folder that everyone with its link may open (documents, sheets and slides in it are saved as Office files);
  - a GitHub project's **Releases** page, or one release's: its files, with the checksums GitHub shows for them;
  - a model's, a dataset's or a space's page on Hugging Face, or a folder in it, with the checksums of its large files.

  An address of one of these (but for an "Index of" page) typed in **Add URL**, or sent from the browser with **Download with DDM**, opens Link grabber too. What you download keeps its folders: `pub` becomes a folder in your General folder, or in the one **Save all to** names, with the same folders in it. A file with a checksum is checked when it is in. Up to 20,000 files are listed, from up to 1,000 folders on the web or 2,000 on FTP; when there is more, or a folder in it can't be opened, the window's title says **(a part of it)**.

Links that come while the window is open join the ones already there. A link that is already in the window isn't added twice.

### Links from all open tabs

With many tabs open, each with something to download, one command lists the links of them all: right-click a page for **Download links from all open tabs with DDM**, or right-click the extension's button for **Download links from all open tabs**. In DDM, an empty Link grabber offers **Get the links of the browser's open tabs**.

![Link grabber with the links of the browser's open tabs, grouped under each tab's title, with their sizes and the text the page shows for each](images/help/grabber-tabs.webp)
*Three tabs' links in one list, each tab's under its title.*

The links come in tab by tab, in the tabs' order; the line under the list says how far DDM is. A tab that shows a file itself, such as a PDF, is listed as that file. Tabs the browser put to sleep are woken one after the other, read, and put back to sleep. Tabs of private windows are read only when you ask in a private window, and then only those.

- **Choose sites...** beside **Source** names the sites whose tabs are read, separated by spaces; a name covers its subdomains. Leave it empty to read every web page you have open. The same box is in **Options → General → DDM's commands in the browsers' right-click menu → Edit...**
- **Group by tab** puts each tab's links under a row with the tab's title, which ticks, opens and closes them together. **Tick all**, **Tick none** and the kinds of file work across all tabs.
- A link found in several tabs is listed once. A video's page open in a tab is listed as that video; the other videos the page suggests come unticked.
- With no sites chosen, DDM asks servers only about the links named as files, since the tabs may be anything you happen to have open. With sites chosen it looks up every link of theirs. It never looks up a link that would sign you out.
- **Close these tabs afterwards** closes the tabs you took something from, once their downloads are added. A tab that went to another page meanwhile, a pinned one, and those you took nothing from stay open.

This needs DDM's extension 2.5 or later. While you send downloads to another DDM, the links of all tabs open on the extension's page instead, in one list to tick.

Magnet links come too. DDM asks the torrent's peers what each one holds and adds it whole; those nobody answers for are told together at the end.

The window can be made as large as you like, and opens next time as you left it.

## The list

The links are in one list, a row each: its tick box, its file's icon and name, then

- **Size**, once DDM has looked the link up (see below), or what it found instead;
- **Link text**: what the page shows for the link;
- **Address**: the link itself.

A file whose own name says nothing (`9f3c2e1b7d4e5f6a.zip`, `20261201.pdf`) takes the link's text as its name, when that says what the file is and no other link has the same.

Click a column's title to sort by it; click it again for the other way, and a third time to go back to the order the links came in. Names sort as people read them (`part2` before `part10`).

The same file linked twice (a mirror with the same name and size, or two links that end at the same address) is shown once, and downloaded once.

Some rows carry a mark after the name, and come unticked:

- **In the list**: the download list has this link already.
- **On disk**: the file is already in the folder it would go to. Tick it anyway and DDM saves it under a numbered name, `report (1).pdf`.

**A split archive** (`movie.part1.rar`, `movie.part2.rar`…, `backup.7z.001`, `backup.7z.002`…, `old.rar`, `old.r00`…, two volumes or more from one site) is one row, its volumes under it: its box ticks them all (half-filled when only some are ticked), its arrow (or a double-click, **Right** and **Left**) opens and closes it, and **Extract when done** on its row extracts it once every volume is in. Its volumes go to one folder.

## Finding and ticking links

- **Search links** (**Ctrl+F**) shows the links whose name, text or address contain what you type. A size finds files by theirs: `>100 KB` (at least that large), `<2 GB` (at most), alone or beside words (`.jpg >100 KB`); a link shows once its server said how large its file is. **Esc** empties it.
  - A page's pictures without its icons: right-click the page → **Download all images with DDM**, click **Tick none**, type `>100 KB`, then click **Tick all**.
- The buttons under it show one kind of file: **Video**, **Audio**, **Archives**, **Documents**, **Programs**, **Images**, **Other** or **Videos** (videos' own pages, see below), those the links have, each with how many there are (**All** shows them all). **Alt+1** to **Alt+9** do the same from the keyboard.
- **Tick all** (**Ctrl+A**), **Tick none** (**Ctrl+Shift+A**) and **Invert** (**Ctrl+I**) act on the links shown: choose **Images**, then **Tick none**, to leave out every picture.
- **Ctrl+click** and **Shift+click** select several rows. **Space** ticks or unticks the selected ones, **Delete** takes them out of the window, **Ctrl+C** copies their addresses, and typing a name's first letters goes to it.

**Hide web pages** (on by default) leaves out links to pages (`.html`, `.php`, an address without a file's name): they are neither shown nor downloaded. A link that turns out to lead to a file (a `download.php?id=7` the server names `Fonts.zip`) shows as soon as DDM knows.

**Videos** are links to a video's page on YouTube, Vimeo, Dailymotion and the like, each with the video's title. They show even with **Hide web pages** on. The ticked ones are never saved as web pages: **Download now** opens the [list window](video.md#playlists-and-channels) with them, to choose one quality and the subtitles for all, and the other links are added as usual.

When nothing is left to show, the window says why: the links lead to web pages, or none match the search. If the page they came from is itself a playlist or a channel, it offers **List the whole playlist** or **List the whole channel**; **Show the web pages** turns **Hide web pages** off.

**Group by site** puts the links under a row for each site they are on (a folder's files under a row for the folder), which ticks, opens and closes like a split archive's.

## Looking links up

As links arrive, DDM asks each server about its file, as IDM's **Download all links** does: twenty-four links at a time, and at most eight from any one site, the links named as files first, so the list fills in within moments without flooding a server. **Looking up sizes: 120 of 340** under the list shows how far it has got. Each link then shows its real name and size:

- the name the server gives the file, or the one at the end of its redirects, or the file a "your download starts in a moment" page leads to;
- **Web page**: the link leads to a page, not a file. It is unticked (and hidden with **Hide web pages**).
- **Offline (404)**: the file isn't there. The link is unticked.
- **Needs a login**: the server wants a user name and password, or the page's cookies.
- **Busy, try later**: the server asked to wait.
- When the look-up failed and something can be done about it, the column says what in short (**Open in browser**, **Download it again**, **Try again later**...). Point at it for the whole sentence.

Turn the look-ups off in **Options → Archives → Look links up when they arrive**. Some file hosts count a look-up as a download.

## Where the files go

Each file goes to its own category's folder (**Options → Save to**), as **Add URL** and IDM put it: videos to Video, archives to Compressed. Tick **Save all to** and choose a folder to put every file there instead.

## Adding the links

The line at the bottom says what would be added: how many links are ticked, of how many, and their size together (and how many have no size known yet).

- **Download now** (**Enter**) adds the ticked links to the queue chosen beside it (the **Main download queue** at first) and starts the queue. It downloads as many files at once as the queue allows.
- **Add to queue** adds them to that queue without starting them, as IDM's import does.
- **Cancel** (**Esc**) closes the window and adds nothing.

Each download keeps its link text as its **Description**. The links come as one batch: no Download complete window opens as each of them finishes (with **Notify when downloads complete** on, one small notification says they are done; see [The tray icon](getting-started.md#the-tray-icon)).

## Extracting archives

DDM itself extracts zip archives (AES-encrypted and Deflate64 ones too), tar, tar.gz and tar.xz archives, and single `.gz` and `.xz` files.

**7z and RAR archives need 7-Zip**, a free program ([7-zip.org](https://www.7-zip.org/)). DDM runs it when it is installed, for split and encrypted archives too. RAR's own extraction code can't be part of a free program like DDM, and 7-Zip extracts 7z best.

**Options → Archives** says whether 7-Zip was found. Without it, a 7z or RAR archive isn't extracted, and the **7-Zip needed** window says so, with a **Get 7-Zip** button (on Linux it names the package to install). Tick **Don't show this again** there and it comes only when you choose **Extract** yourself.

An archive is extracted:

- when its row in Link grabber says **Extract when done**,
- when **Options → Archives → Extract archives when their download completes** is on (off by default), for any other download,
- when you right-click a finished archive and choose **Extract**.

A split archive is extracted once, when its last volume is downloaded. The files go next to the archive:

- into a folder named after the archive when it holds several things at its top (or always, or never: **Options → Archives**),
- a file that is already there is kept, and the new one is numbered: `report (1).txt`.

Extracted files are marked as coming from the internet, as the archive is, so Windows still warns before running a program from it.

DDM extracts safely. A name that would lead outside the folder is left out, and so is a link to somewhere else on the disk. An archive that would write far more than its size, or more than the disk has room for, stops before it fills it. When something goes wrong, nothing but the archive is left behind.

The download's log (hover over it in the list) says what happened: **Extracted 12 files to …**, or why not, for example **Couldn't extract movie.7z.001: volume 3 of it is missing**. An encrypted archive opens the **Archive password** window. Type the password and click **Extract**, or **Cancel** to leave the archive as it is.

## Next steps

- [Adding downloads →](adding-downloads.md)
- [Options → Archives →](options.md#archives)
- [Browser integration →](browser-integration.md)
