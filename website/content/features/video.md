---
name: Video downloads
title: Download videos from YouTube and other sites
headline: Paste a video's page. Pick the quality.
line: Videos from YouTube, Vimeo, TikTok and well over a thousand other sites, in the quality you choose.
lede: DDM downloads videos from their web pages with yt-dlp, the open-source tool whose community keeps it working as sites change. You pick the quality; the video joins your other downloads.
description: Download videos from YouTube, Vimeo, TikTok and over a thousand other sites with Dannex Download Manager and yt-dlp, in the quality you choose.
group: downloading
order: 30
since: 0.1.0
shot: images/help/video-qualities.webp
shot_alt: Download video from a page: a page's qualities and the sound alone, with their sizes
where: Tasks → Download video from a page...
help: video.md
---

## One window for any video page

Give a video's page address to **Add URL** (**Ctrl+N**) and DDM sees that it is a video page:
**Download video from a page** opens and looks it up. YouTube, Vimeo, Dailymotion, Twitch,
TikTok, Instagram, Reddit and well over a thousand other sites work. With the
[browser extension](/features/browser-extension.html), the button over a video opens the same
window.

The list shows each quality with its size, best first, and the sound alone at the end. Check
**Save to** and **File name**, then click **Download Now**, or **Later** to put it in the list
for later. The video gets its own row and progress window, like any other download.

Where a site offers a video both as a file and as a stream, DDM takes the file: on YouTube that
means full speed over several connections, and about a third of the size of its 1080p "Premium"
stream.

## Two helpers, checked before use

DDM doesn't do this alone, and doesn't pretend to. **yt-dlp** reads the page and downloads the
video. **ffmpeg** joins the picture and the sound when a site keeps them apart, which most sites
do for their higher qualities. Both come with DDM: the Windows setup gets them while it
installs, and DDM gets any that is missing by itself once it is online, from their official
releases, checked against what their publishers sign before it uses them. On Linux and macOS DDM
uses the system's ffmpeg.

Without ffmpeg you still get the qualities that come with their sound.

## What it won't do

Videos protected with DRM, as most paid streaming services use, can't be downloaded, and DDM
doesn't try. Downloading may be against some sites' terms: checking that is up to you.

Sites change often, and a newer yt-dlp usually fixes a video that stopped working. DDM looks for
a newer yt-dlp once a session; [the help](video.md#if-a-video-wont-download) shows how to get the
newest one at once.

## Playlists, subtitles and MP3

<!--@coming 0.5-->

![The video window listing a playlist's videos, each with its length and a box to tick, and one quality for all](images/help/video-playlist.webp)
*A playlist: every video ticked, one quality for all.*

- **Playlists and channels**: paste a playlist's or a channel's address and the window lists its
  videos, all ticked. One quality applies to all of them, and they go into a folder named after
  the list. A channel is listed 50 videos at a time, with **Load more**.
- **Subtitles**: tick as many languages as you want, the uploader's and the site's automatic
  captions together, never the site's machine translations. They are saved beside the video, or
  put inside an MP4 or MKV file with ffmpeg.
- **The sound alone**: **Audio only MP3** at its best variable bitrate or at 320, 256, 192 or
  128 kbps, **Audio only OPUS**, and **Audio only FLAC**, with an honest note that FLAC can't
  add quality the site's sound doesn't have.
- **Videos that need you signed in**: **Options → Sites Logins → Cookies for video sites** lets
  yt-dlp read a browser's cookies, for pasted links. Chrome, Edge and Brave lock theirs on
  Windows, and the window says so; Firefox works, and so does the button over the video.
- **Your own yt-dlp and ffmpeg**: **Helpers...** takes a copy you already have.
