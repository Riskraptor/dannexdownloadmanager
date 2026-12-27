---
name: Torrents
title: Download torrents and magnet links
headline: Torrents and magnet links, in the list you already use.
line: Magnet links and .torrent files beside your other downloads, queued and scheduled like any of them.
lede: DDM downloads torrents itself, with no second program to install. Pick the files you want, watch the peers and the pieces come in, and keep sharing if you like.
description: Dannex Download Manager downloads torrents and magnet links: choose the files, see peers, trackers and pieces, and queue them with your other downloads.
group: downloading
order: 50
since: 0.1.0
shot: /assets/screens/torrent-light.webp
shot_alt: A torrent's progress window on its Pieces tab: a square for each piece, filled once it's here
where: Tasks → Add magnet link..., or the toolbar's Add Torrent
help: torrents.md
---

## One list for everything

Click **Add Torrent** on the toolbar to open a `.torrent` file, or use the arrow next to it for
**Add magnet link...**. A magnet link pasted into **Add URL** works too. Torrents land in the same
list as your other downloads, marked **Torrent** in the **Source** column, and go into queues and
the Scheduler like them.

The torrent engine is written in Rust, and every piece is checked against the torrent's
fingerprint, so a peer can't slip in altered data.

## Only the files you want

![Add torrent with a torrent's files as a folder tree, the folder they go to, and Download Now](images/help/torrent-add.webp)
*Untick what you don't want, then Download Now.*

**Add torrent** shows the torrent's files as a folder tree. Untick what you don't need;
**Selected** shows how many files and how much data are left. Torrents have their own category
and folder, `Downloads\Torrents` by default.

Double-click a torrent for its progress window. Its tabs show each file, the peers you get it
from, the trackers, a map of the pieces, and the share ratio.

## Sharing is your choice

A finished torrent stops, like any download. Turn on **Keep sharing torrents after they finish**
in **Tasks → Torrent settings...** to go on uploading to others.

Plainly: everyone sharing the same torrent sees your IP address. That is how BitTorrent works,
and no setting changes it. To hide it, use a VPN for the whole computer.
[Torrents and your security](torrent-security.md) says what others can see.

## What is in it, before you add it

<!--@coming 2.5.0-->

**Add torrent** shows a film's or a series' picture, year, rating and story beside its files, with
the main film already chosen and the episodes by season, each with its name. The download
list and torrent search show the picture and the story too. DDM never looks up a private torrent,
and Movies settings turn it off. The picture and the story come from
[The Movie Database (TMDB)](https://www.themoviedb.org/), which is sent only the title and the
year. This product uses the TMDB API but is not endorsed or certified by TMDB.

Give the torrent a name of its own there, or add several with one answer: the folder and the
choices of the first go for all of them. A drive that is too full is said before the download
starts, not halfway.

## Watch it now, or later

<!--@coming 2.5.0-->

**Watch now** in **Add torrent** opens only the [Dannex Player](/features/player.html), not the
download's window as well, and DDM brings what you are about to see first. A torrent already in
your list plays that one. Press **Save** in the player, the progress window or the list to keep
what you watch as an ordinary download; otherwise it clears itself away, as on the
[Movies](/features/movies.html) page.

**Watch later** puts a torrent on a list to come back to. Nothing downloads until you ask.

## A better neighbour in a queue

<!--@coming 2.5.0-->

- A torrent nobody is sharing **steps aside** so that the next one can download, and is tried again
  later.
- **Download a file first**: right-click a file, and it comes before the others.
- **Each torrent can share its own way**, whatever the settings say for the rest, and sharing can
  stop once enough others share it.
- **Saved searches** tell you when a new torrent appears for your words. Nothing downloads by
  itself.
- **A torrent's hash alone**, pasted in **Add torrent**, **Add URL** or Search, is taken as its
  magnet link.

## More control

<!--@coming 0.5-->

- **Download in order**, to watch a video while it downloads, with each file's first and last
  pieces early. Other torrents fetch the rarest pieces first.
- **Torrent commands** in the right-click menu: **Recheck files**, **Reannounce**, **Add
  trackers...** and **Copy magnet link**. Files can be ticked and unticked while it runs.
- **Limits**: stop sharing at a share ratio or after some minutes, and cap what torrents send,
  all together or one by one.
- **The network is yours to choose**: incoming connections, UPnP, a fixed port, the DHT, local
  peers, a SOCKS5 proxy, an IP blocklist, and one network adapter (a VPN's) with a kill switch.
- **Safer files**: DDM asks before writing into files already in the folder, refuses names the
  system can't write safely, and marks the files as downloaded from the internet.
- [RSS feeds](/features/rss.html) that add new torrents by rule, and torrents sent to a
  [debrid account](/features/debrid.html) instead of to peers.
