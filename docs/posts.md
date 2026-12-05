# Posts: every photo and video in one link

Paste or share the link to a post on a social site, and DDM saves what is in it: the photos, the videos, or both. A Facebook post with three photos and a video gives four files, an Instagram carousel each of its slides, a post on X its four pictures, a TikTok photo slideshow its photos and its sound. A post that holds a single video goes on to the usual video window, a single photo to the usual Download File Info.

DDM reads the post with its two helpers at once: [the video helper](video.md#the-video-tools) for the videos (in the quality you choose, sound and picture joined) and [the gallery helper](galleries.md) for the photos. Both come with DDM: it gets the gallery helper the first time a post needs it, by itself.

## Download a post

1. Click **Add URL** and paste the post's address, for example `https://x.com/someone/status/1800000000000000000`. The same happens when the link comes from the browser (**Download with DDM** on a link to a post, the button over a video in a post), from the command line, or from your phone (below).
2. **Download a post** opens and says "Looking for the post's photos and videos...". The first time, it may say "Getting ready..." while it gets the gallery helper.
3. What the post holds decides what comes next:
   - **One video**: the [video window](video.md#choose-the-quality) opens for it, as for any video's page, with its qualities.
   - **One photo**: **Download File Info** opens for it, as for any file, named after the post.
   - **Several**: the window lists them, every one ticked, each with its kind (photo, video, sound), its file name and its size or length when the site says. Untick the ones you don't want, or use **Select all** and **Select none**.
4. Check **Save to**: the Video category's folder for a post with videos, the General category's for one with photos only. Several files go into a folder of their own there, named after the post (the line under **Save to** says its name).
5. **Video quality** applies to every video in the post: **Best quality**, **Up to** a height, or the sound only, as for a [playlist](video.md#playlists-and-channels).
6. Click **Download Now**, or **Later** to add them without starting.

Each item becomes a download of its own in the list, named after the post: who posted it and the first words of its text, with its place when there are several, for example `Night Sky Club - Full moon over the lake (2 of 5).jpg`. **Download Now** starts them as a queue. Each video is looked up afresh when it starts, so a post added with **Later** still downloads days afterwards.

![Download a post listing a post's photos, a video and its sound, all ticked](images/help/post.webp)
*A post of several: every item ticked, one quality for its videos.*

## From your phone

Share a post from the Facebook, Instagram, X, TikTok or Reddit app to **DDM**, and send it to your computer. The phone can't read a post itself (it is a page, not a file), so the share sheet says "A post: DDM on a computer saves each photo and video in it" and offers your paired computers; with none paired, it says to pair one first.

The computer saves every photo and video in the post, its videos in the quality the phone chose (or the phone asks, when it is set to ask each time). **Choose on the computer** opens **Download a post** there instead. A post that can't be read (one that needs signing in, a deleted post) adds nothing; the computer's log says why.

## Posts that need signing in

Some sites show a post only to people signed in: Instagram's photo posts, private accounts, and sites that turn away visitors they doubt (Reddit may, from some networks). The window then says so plainly. Sign in to the site in your browser, choose that browser in **Options → Sites Logins → Cookies for video sites** ([how](video.md#sites-that-want-you-signed-in)), and click **Try again**: both helpers then read the post as you see it. DDM saves only what the site shows you; it never goes around a site's sign-in.

## Share links

Apps hand out short links to posts: `facebook.com/share/p/…`, `fb.watch/…`, `vm.tiktok.com/…`, `pin.it/…`, `redd.it/…`, Reddit's `/s/` links, `t.co/…`. DDM follows such a link to the post it leads to first, then reads that post.

## From the command line

`dannexdownloadmanager-cli post-info URL` lists a post's items; `post-get URL -o folder` downloads them all ([command line](command-line.md#dannexdownloadmanager-cli)).

## What was tested

Real public posts, read with the video helper 2026.11.23 and the gallery helper 1.32.22 on 2026-12-05, without signing in. Sites change; a newer helper usually follows them.

| Site | Post | Result |
|---|---|---|
| X | four photos | 4 photos |
| X | a photo and a video | 1 photo and 1 video, both downloaded |
| X | a GIF | one video: the video window |
| X | a video | one video: the video window |
| Instagram | a carousel of three videos | 3 videos, each downloaded on its own |
| Instagram | a photo post | needs signing in (Instagram shows its photos only to people signed in) |
| Facebook | a post with 40 photos | 40 photos |
| Facebook | an album | 6 photos |
| Facebook | a photo | one photo: Download File Info |
| Facebook | a video, a reel | the video window, at once |
| TikTok | a photo slideshow | 16 photos and its sound |
| TikTok | a video | the video window, at once |
| Pinterest | a pin of three photos | 3 photos |
| Pinterest | a video pin | one video: the video window |
| Tumblr | a post of two photos | 2 photos |
| Bluesky | a post with a photo | one photo: Download File Info |
| Reddit | a gallery, a video | turned away from the test's network: needs signing in |
| Threads | a post | not read by either helper yet: "Nothing to download in this post" |

## Next steps

- [Video downloads →](video.md)
- [Image galleries →](galleries.md)
- [Remote control and the phone app →](remote-control.md)
