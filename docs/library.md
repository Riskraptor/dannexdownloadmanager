# Library

The **Library** node in the categories tree, under **Finished**, shows the videos and music you
downloaded the way you think of them, in the list's place. Its number is how many wait in
**Continue watching**.

| Shelf | What it holds |
|---|---|
| **Continue watching** | Videos you started and didn't finish, the most recent first, each with a thin bar and how much is left ("23 min left"). |
| **Series** | Episodes grouped by show and season, read from their names (`Show.S01E02`, `1x02`, `Season 1/05 - Title`). Each show offers its next episode. |
| **Movies** | The other videos, by title ("The.Film.2019.1080p" shows as *The Film*, 2019). |
| **Music** | Songs by album (their folder). |
| **Recently added** | The latest finished downloads. |

The tabs at the top (**All**, **Series**, **Movies**, **Music**) show one shelf whole; **See all**
does the same from a shelf's heading.

## Playing

One click plays in the Dannex Player from where you left it. An episode plays with the rest of
its show after it, a song with the rest of its album. A show's or album's tile opens its page:
seasons and episodes, or tracks, with a **Resume** or **Play** button. **Esc**, **Backspace** or
the mouse's back button go back.

A video played to its end, or closed in its last moments (its credits), counts as watched: it
gets a small tick and leaves Continue watching.

Right-click a video for **Play from the start**, **Mark as watched** or **Mark as unwatched**,
**Remove from Continue watching** and **Open folder**. Right-click the Library node itself for
your Continue watching from anywhere in DDM.

## Pictures

Each video shows a frame from a tenth of the way in, and each album its cover, made in the
background with ffmpeg (DDM's own on Windows; on Linux and macOS, your system's) and kept in DDM's
data folder (`library\thumbs`). Until then, or without ffmpeg, a tile shows its file type's icon.

Files you moved or deleted leave the Library by themselves.
