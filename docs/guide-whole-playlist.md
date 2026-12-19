# Tutorial: download a whole playlist or channel

[← Back to docs index](README.md)

Save every video of a playlist, or of a whole channel, in one quality and with the subtitles you want, each playlist in a folder of its own.

## Start from your browser

With [the browser extension](browser-integration.md), any of these opens the list in DDM:

- **On a video played from a playlist**, point at the video: the button over it is in two halves, **This video** and **Whole playlist (6)**. Click the second.
- **On the playlist's own page**, click **Download this playlist (6 videos)** in the page's corner.
- **On a channel's page**, right-click DDM's button in the browser's toolbar and choose **Download this channel**.
- **On a link** to a playlist or a channel, right-click it and choose **Download with DDM**.

## Or start in DDM

1. Copy the address of the playlist (`youtube.com/playlist?list=...`) or the channel (`youtube.com/@name`).
2. In DDM, choose **Tasks → Download video from a page...**, paste it and click **Look up**.

Pasted the address of one video of the playlist instead? DDM shows that video, and above it **This video is in the playlist ...** with **Download the whole playlist** beside it.

## Choose what to download

1. **A playlist** lists its videos, all ticked. Untick the ones you don't want. **A channel** lists its playlists with how many videos each has, and **All its videos**, **All its Shorts** and **All its live streams**: tick what you want. To pick single videos of the channel instead, click **Choose videos...**.
2. Pick one **Quality** for all. A video that doesn't have it comes in the nearest one below.
3. In **Subtitles**, tick the languages you want on every video. **More languages...** has them all, with a search box. With **Automatic ones where there are no others** ticked, a video whose uploader gave no subtitles in a language gets the site's own, made from speech or translated.
4. Leave **Number the files by their place in the list** ticked to get `01 - First video`, `02 - Second video`: they sort, and play, in order.
5. Tick **Keep it up to date** if you want new videos to be downloaded as they are published.
6. Click **Download Now**.

## While it downloads

Each video is a row of its own in the list, in a folder named after the playlist (inside a folder named after the channel, for a channel). The main queue runs a few at a time, as many as you set in the [Scheduler](queues-and-scheduler.md).

- **Videos you have already are skipped.** Download the same playlist again next month and only the new ones come.
- **You can close DDM.** A channel can take a while to read, as DDM asks the site for its playlists one after another. It goes on where it was when DDM starts again. **Tasks → Adding the videos...** shows how far it is, and stops it.
- **At the end, DDM says what is missing**, if anything: *Subtitles missing for 2 of 6 videos: Croatian*. A video without the language you chose is downloaded all the same.

## Good to know

- **Subtitles translated by YouTube** are refused to programs much of the time. DDM asks for them slowly, one at a time, and again a little later. If they still don't come, you get the captions in the language spoken, and DDM says so. For one video there is a better way: turn the captions on in YouTube's player for a moment, then use the **Download video** button. DDM then asks the way the player did.
- **Languages ticked by themselves.** Choose yours once in **Options → Regional → Subtitles with videos**: they are ticked for every video, playlist and subscription from then on.
- A private playlist needs you signed in: start from your browser, so that DDM asks with your cookies. Private and deleted videos in a list can't be downloaded and are greyed out.
- Downloading may be against some sites' terms; that is up to you to check.

## Next steps

- [Playlists and channels in detail →](video.md#playlists-and-channels)
- [Download a single video →](guide-video-from-page.md)
- [Back to the docs index →](README.md)
