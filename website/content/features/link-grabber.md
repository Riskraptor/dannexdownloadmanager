---
name: Link grabber
title: Link grabber and archive extraction
headline: Every link on a page. Only the ones you tick.
line: A page's links gathered, sorted into packages and checked online, then the archives unpacked when they arrive.
lede: Link grabber collects many links at once, from the browser, a text file or the clipboard. It sorts them into packages, shows which ones are really there, and DDM can unpack the archives once they are downloaded.
description: Dannex Download Manager's link grabber collects a page's links, sorts them into packages, checks which are online and extracts the archives they bring.
group: downloading
order: 70
since: 0.5
shot: images/help/link-grabber.webp
shot_alt: Link grabber listing the links of a page in packages, with their names, sizes and whether they are online
where: Tasks → Link grabber...
help: link-grabber.md
---

## Links from anywhere

Right-click a page in the browser for **Download all links with Dannex Download Manager**, or
select part of it for **Download selected links with Dannex Download Manager**. The page's referrer and cookies go with each
link. You can also import a text file or an `.ef2` export with **Tasks → Import**, drop a list on
the download list, or open **Tasks → Link grabber...** and paste any text with **Ctrl+V**: every
web address in it is added.

A link that is already in your download list goes under **Already in the list**, unticked.

## Every open tab, one list

<!--@coming 2.5.0-->

![Link grabber with the links of the browser's open tabs, grouped under each tab's title, with their sizes and the text the page shows for each](images/help/grabber-tabs.webp)
*Three tabs' links in one list, each tab's under its title.*

Right-click a page or DDM's button in the browser and choose **Download links from all open tabs**.
Link grabber lists every tab's links with their names and sizes: tick them all, a tab at a time,
or one by one, and they go to one folder. **Choose sites...** names the sites whose tabs are read,
and **Close these tabs afterwards** closes the tabs you took files from.

A whole folder is listed to tick as well: an FTP server's, an "Index of" page, a Google Drive
folder, GitHub releases and Hugging Face. Search takes a size, so `>100 KB` leaves a page's icons
out.

## Sorted into packages

The volumes of one split archive (`movie.part1.rar`, `movie.part2.rar` and so on) form one
package, the other links of a page another, and the rest go into **Various files**. Tick a
package to take all its links. Each package has its own folder, an archive password, and
**Extract when done**.

**Start** adds the ticked links to the **Main download queue** and starts it; **Add to queue**
adds them without starting.

## Checked before you download

As links arrive, DDM asks each server about its file, a few at a time. Each link then shows its
real name and size, and whether it is **Online**, **Offline (404)**, **Needs a login** or
**Busy, try later**. Offline links come unticked, so you don't queue what isn't there. Links to
web pages are hidden by default.

Some file hosts count a look-up as a download: turn the look-ups off in **Options → Archives**.

## Archives unpacked when they arrive

![Options on its Archives page: extracting archives when they are downloaded, and Link grabber's look-ups](images/help/options-archives.webp)
*Options → Archives: extract every archive, or only the packages that ask.*

DDM extracts ZIP (encrypted ones too), TAR, TAR.GZ, TAR.XZ, GZ and XZ itself. 7z and RAR need
7-Zip, a free program: RAR's own extraction code can't be part of a free program like DDM. When
7-Zip isn't installed, a window says so, with a button to get it.

A split archive is extracted once its last volume is in. Extraction is careful: a name that
would lead outside the folder is left out, an archive that would fill the disk stops first, and
an existing file is never overwritten. The archive itself goes to the Recycle Bin only when you
ask.
