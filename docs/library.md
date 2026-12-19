# Library

The **Library** node in the categories tree, under **Finished**, shows the videos and music you
downloaded in the list's place, sorted by what they really are. Its number is how many wait in
**Continue watching**.

It opens on **All**: a row of **Continue watching** (videos you started and didn't finish, the
most recent first, each with a thin bar and how much is left, "23 min left"), then every video
and song you downloaded, each once. Above it:

- **The filter** (the first drop-down) shows one kind only, with how many there are of each:

  | Choice | What it holds |
  |---|---|
  | **All** | Everything, each file once. |
  | **Movies** | Films: videos named as films ("The.Film.2019.1080p" shows as *The Film*, 2019), and other videos 20 minutes long or more. |
  | **Series** | Episodes grouped by show and season, read from their names (`Show.S01E02`, `1x02`, `Season 1/05 - Title`). Each show offers its next episode. |
  | **Music** | Songs, by album (their folder). A video site's "audio only" download is a song whether it was saved as `.mp3`, `.m4a`, `.webm` or `.mp4`. |
  | **Videos** | Short videos that aren't films: music videos, clips from video sites. |
  | **Podcasts** | Podcasts and audiobooks: sounds named as podcasts, or 20 minutes long or more. |

- **The order** (the second drop-down): **Newest first**, **By name**, **Longest first** or
  **Biggest first**.
- **Group shows and albums** puts a show's episodes on one tile and an album's songs on another
  (an album is a named folder of several songs; songs in your downloads folder stand alone).
  Untick it to see every file on its own tile.
- **The search box** finds files by their title, file name, show, episode title or album. A
  search lists the files themselves. **Esc** clears it.

DDM knows what a file really is by reading the start of it: whether an MP4, M4A, MOV, MKV or WebM
file holds a picture or only sound, and how long it is. Other files go by their name, as before.
The reading happens once, in the background, when a download is new to the Library.

## Playing

One click plays in the Dannex Player from where you left it. An episode plays with the rest of
its show after it, a song with the rest of its album. A show's or album's tile opens its page:
seasons and episodes, or tracks, with a **Resume** or **Play** button. **Esc**, **Backspace** or
the mouse's back button go back.

A video played to its end, or closed in its last moments (its credits), counts as watched: it
gets a small tick and leaves Continue watching.

A film opened with **Watch now** and not saved isn't in the Library: it is under **Continue
watching** on the [Movies](movies.md) page until you save it.

Right-click a video for **Play from the start**, **Mark as watched** or **Mark as unwatched**,
**Remove from Continue watching** and **Open folder**. Right-click the Library node itself for
your Continue watching from anywhere in DDM; **See all** after Continue watching's row shows it
whole.

## Play while downloading {#play-while-downloading}

A video or a song needn't be finished: click **Play while downloading** in its progress window, or
right-click it in the list and choose it, the menu's first item. A download that waits starts. DDM
brings the part you watch first, wherever you go in it, and the rest of the file after it; close
the player and the download goes on as usual.

- A site that sends a file only from its start can't be hurried: go ahead in the video and the
  player waits until the download gets there, and says so.
- A download whose size the site doesn't say, and a site's video that DDM puts together from
  several streams, play once they are done.
- Torrents play this way too: see [Torrents](torrents.md#play-while-downloading).

## The Dannex Player for every video

The Dannex Player plays any video or music on your computer too, not only your downloads:

- **Tasks → Play a file in Dannex Player...** asks for a file and plays it, with the rest of its
  folder after it (a series' next episodes, an album's next tracks).
- **Tasks → Make Dannex Player the default player...** makes it what opens your videos and music
  when you double-click them. On Windows, DDM adds the Dannex Player to **Open with** and opens
  Windows' **Default apps** on it: Windows lets no program make itself the default, so you click
  **Set default** there. On Linux, DDM does it at once. On macOS it isn't offered yet: the Finder
  hands files to an app in a way DDM can't take yet.
- Opened that way, a file plays at once, without DDM's window. If DDM wasn't running, it closes
  again with the player, unless a download is running or you opened its window.

Its controls are at the bottom: the seek bar shows what has come (a torrent's pieces as they
arrive) and the chapters, and each button says what it does when you point at it.

## Pictures

Each video shows a frame from a tenth of the way in, and each album its cover, made in the
background by the joining and converting helper (DDM's own on Windows; on Linux and macOS, your
system's) and kept in DDM's data folder (`library\thumbs`). Until then, or without that helper, a
tile shows its file type's icon.

Files you moved or deleted leave the Library by themselves.
