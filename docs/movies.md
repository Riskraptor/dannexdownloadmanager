# Movies

The **Movies** node in the categories tree is a page of films to look through: films that are free
to watch, what is popular now, and the films you put aside for later.

## Films free to watch

![The Movies page in DDM's main window, with a row of films that are free to watch](images/help/movies.webp)
*Movies, under the categories: films that are free to watch.*

Films in the public domain, and films their makers let everyone share, play at once: click one,
then **Watch now**. DDM streams it from the Internet Archive while it downloads, in the Dannex
Player. **Download** saves it as an ordinary download instead.

The row **Free to watch** on the first page opens the whole list; the drop-down beside the search
box shows one kind (comedy, horror, silent films...). The list comes with DDM, so it can be looked
through without the internet.

The list holds films recorded as being in the public domain, and films published under an open
licence (each film's page says which). The rules can differ in your country.

## Every other film

You can search for any film or series and read about it: its picture, its story, who plays in it,
how long it is, its seasons and episodes, its trailer. That comes from The Movie Database (TMDB).
DDM offers **Watch now** only for films that are free to watch, or that you already have: one in
your Library shows **Play**.

![A film's page on Movies: its picture, year, length, kinds and rating, Watch later, and the start of its story](images/help/movies-film.webp)
*A film's page, here an open film shown with test data. This product uses the TMDB API but is not endorsed or certified by TMDB.*

## Continue watching

A film you opened with **Watch now** and didn't finish waits here, with a thin bar for how far you
got. Click it to go on from the same second; nothing is fetched again. Right-click it for
**Continue watching**, **Save** (it becomes an ordinary download in your torrents folder) and
**Delete it now**. A torrent whose name says which film or series it is shows that one's picture
and title; its story shows under the pointer.

What is kept clears itself away:

- an hour after you watched it to the end;
- two weeks after you last watched it, if you didn't finish it: it then moves to **Watch later**,
  and DDM still knows where you were;
- sooner, the oldest first, when these films take more than 20 GB together or their drive is nearly
  full.

**Settings...** on the Movies page changes the days and the size. It can also delete a film as soon
as you close it, or save everything you watch.

## Watch later

Right-click a film, or a torrent in [Torrent search](torrent-search.md), and choose **Watch
later**. In **Add torrent**, it is under the film's picture. The list is the button at the top of
the Movies page. Nothing is downloaded until you ask for it.

## What is sent, and when

DDM asks TMDB when you open the Movies page, and when you look at a torrent that is a film or a
series: in **Add torrent**, in Torrent search, or selected in the download list. Untick **Look up a
film's picture and story** in **Settings...** on the Movies page to stop that.

A torrent's name can be read in more than one way (two titles, a year that belongs to the title), so
DDM may ask for a few titles until one is surely the film. When none is, it shows no picture rather
than a wrong one.

TMDB is sent the title, the year and your language. It is never sent file names, a torrent's hash,
or anything about you, and nothing is asked for a private torrent or one whose name says it is adult. Like the rest of DDM's traffic it
goes through your proxy and the network adapter you chose. Answers and pictures are kept on your
computer for a while so they needn't be asked for again; **Forget what was looked up** in
**Settings...** deletes them.

This product uses the TMDB API but is not endorsed or certified by TMDB.
