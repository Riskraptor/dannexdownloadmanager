// How the download button over videos looks (a part of video.js): its icon, its texts' English
// (when the browser has none), its style sheet and its markup.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  const LOGO = "data:image/png;base64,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";
  const FALLBACK = {
    video_download: "Download video",
    video_more: "More options",
    video_hide_here: "Hide on this video",
    video_close: "Close",
    video_settings: "Button settings...",
    video_sent: "Sent to DDM",
    video_failed: "Dannex Download Manager isn't installed or didn't start",
    video_off: "The download button is off on this site",
    video_drm: "Protected video: it can't be saved",
    video_drm_audio: "Protected audio: it can't be saved",
    video_protected: "Protected",
    video_download_audio: "Download audio",
    video_unnamed: "Open the video's own page and try there",
    video_open_post: "Open the post, then use the button there",
    video_drag: "Drag to move it along the video's edge",
    video_looking: "Looking up the qualities…",
    video_open_mdm: "Open in DDM…",
    video_no_choices: "No video to download here",
    video_playlist: "A list of videos: choose them in Dannex Download Manager",
    video_no_ytdlp: "DDM is getting ready for videos. Try again in a moment.",
    video_too_long: "Looking up took too long",
    video_busy: "Dannex Download Manager is busy with other videos",
    video_queued: "Added to the queue",
    video_failed_lookup: "Could not look it up",
    video_tab_video: "Video",
    video_tab_audio: "Audio",
    video_audio_original: "Audio only, original $1",
    video_audio_only: "Audio only $1",
    video_audio_original_short: "Original $1",
    video_pick_waiting: "Starting as soon as DDM is ready…",
    video_pick_gone: "That quality isn't available: choose another",
    video_kind_quality: "$1 file, quality $2",
    video_kind_audio: "$1 file, original audio",
    video_kind_vbr: "$1 file, variable bitrate",
    video_kind_rate: "$1 file, $2 kbps",
    video_kind_file: "$1 file",
    video_kind_length: "$1 file, $2",
    video_length_hm: "$1 h $2 min",
    video_length_ms: "$1 min $2 sec",
    video_length_s: "$1 sec",
    video_whole_list: "Whole playlist…",
    video_this: "This video",
    video_whole: "Whole playlist",
    video_whole_count: "Whole playlist ($1)",
    video_list_page: "Download this playlist",
    video_list_page_count: "Download this playlist ($1 videos)",
    video_all: "Download all $1 videos",
    video_all_sent: "$1 videos sent to DDM",
    video_joins: "joined",
    video_joins_title: "Its picture and its sound come apart: they are joined into one file",
  };
  // Options → Download panels → Button look: the dark panel, for `.dark` (always) and `.auto`
  // (when the system is dark); light is the panel as drawn above.
  function dark(k) {
    return `
.pill${k} { background: linear-gradient(#3b4351, #2c323c 48%, #232932 52%, #2b313b); color: #e9eef5; border-color: rgba(255, 255, 255, .2); box-shadow: 0 4px 14px rgba(0, 0, 0, .5), 0 1px 0 rgba(255, 255, 255, .12) inset; }
.pill${k} .more, .pill${k} .whole, .pill${k} .close { border-inline-start-color: rgba(255, 255, 255, .14); }
.pill${k} .go:hover, .pill${k} .more:hover, .pill${k} .whole:hover { background: linear-gradient(rgba(74, 116, 168, .6), rgba(52, 92, 142, .6)); }
.pill${k} .go:active, .pill${k} .more:active, .pill${k} .whole:active { background: rgba(62, 104, 156, .75); }
.pill${k} .close:hover { background: rgba(168, 54, 54, .55); color: #ffd9d9; }
.pill${k} .close:active { background: rgba(190, 64, 64, .7); }
.pill${k} .more svg { color: #b9c8d9; }
.pill${k}.drm { background: linear-gradient(#4b3d1d, #3a2f16); border-color: #c99a2e; color: #f6e0aa; }
.pill${k}.ok { background: linear-gradient(#20402d, #183324); border-color: #40b470; color: #c0f1d3; }
.pill${k}.err { background: linear-gradient(#482323, #3a1b1b); border-color: #d65b5b; color: #ffd2d2; }
.menu${k} { background: #232932; color: #e9eef5; border-color: rgba(255, 255, 255, .16); box-shadow: 0 12px 32px rgba(0, 0, 0, .6); }
.menu${k} button:hover, .menu${k} button:focus-visible { background: #34475f; }
.menu${k} hr { border-top-color: rgba(255, 255, 255, .12); }
.menu${k} .pick .size, .menu${k} .pick .title { color: #a0b4c9; }
.menu${k} .pick .joins { color: #a0b4c9; border-color: #4b5969; }
.menu${k} .tab { color: #a0b4c9; }
.menu${k} .tab[aria-selected="true"] { color: #e9eef5; border-bottom-color: #5ca2f2; }
.menu${k} .note { color: #b9c8d9; }
.menu${k} .note .why { color: #93a6ba; }
.picks${k}.refining { background: linear-gradient(90deg, rgba(92, 162, 242, 0), rgba(92, 162, 242, .8), rgba(92, 162, 242, 0)) -40% 1px / 40% 2px no-repeat, #232932; }
.menu${k} .pick.waiting { background: #34475f; animation-name: ddm-wait-dark; }
@keyframes ddm-wait-dark { from { background: #34475f; } to { background: #42597a; } }
`;
  }
  const CSS = `
:host { all: initial; }
* { box-sizing: border-box; }
/* A light, glossy panel that stands out over a dark video, with our icon: the classic download
   button's feel, made modern (rounded, crisp type, soft shadow and motion). */
.pill {
  display: flex; align-items: stretch; height: 34px; border-radius: 9px;
  background: linear-gradient(#ffffff, #f1f4f8 48%, #e3e8ef 52%, #eef2f6);
  color: #17324d; border: 1px solid rgba(23, 50, 77, .28);
  box-shadow: 0 4px 14px rgba(0, 0, 0, .32), 0 1px 0 rgba(255, 255, 255, .9) inset;
  font: 600 13px/1 "Segoe UI", system-ui, -apple-system, Roboto, sans-serif;
  opacity: 0; transform: translateY(-3px) scale(.98);
  transition: opacity .16s ease-out, transform .16s ease-out, filter .12s;
  user-select: none; -webkit-user-select: none; touch-action: none; white-space: nowrap;
}
.pill.shown { opacity: 1; transform: none; }
.pill.shown.resting { opacity: .5; }
.pill.dragging { cursor: grabbing; box-shadow: 0 10px 28px rgba(0, 0, 0, .45); transition: none; }
.pill.dragging .go { cursor: grabbing; }
/* Over copy-protected media: "Protected", amber, its click says why (#drm). */
.pill.drm { background: linear-gradient(#fffaf0, #f3e6c4); border-color: #a87b16; color: #5c4208; }
.pill.drm .go { cursor: help; }
.pill.ok { background: linear-gradient(#f2fff6, #d4f3df); border-color: #2f9a5b; color: #135c33; }
.pill.err { background: linear-gradient(#fff4f4, #f6d6d6); border-color: #c24848; color: #7d1f1f; }
button {
  /* all: unset resets box-sizing too, past the rule above: without it a menu item's 100 % width
     plus its padding ran past the menu's edge (#81). */
  all: unset; box-sizing: border-box; display: flex; align-items: center; gap: 8px;
  color: inherit; cursor: pointer; font: inherit;
}
.go { padding-block: 0; padding-inline: 8px 12px; border-start-start-radius: 8px; border-end-start-radius: 8px; cursor: grab; }
.more { padding: 0 9px; border-inline-start: 1px solid rgba(23, 50, 77, .18); }
.close { padding: 0 8px; border-inline-start: 1px solid rgba(23, 50, 77, .18); border-start-end-radius: 8px; border-end-end-radius: 8px; }
/* "Whole playlist (6)" beside the button's own words, on a video played from a playlist; not
   while the button says how a click went. */
.whole { padding: 0 11px; border-inline-start: 1px solid rgba(23, 50, 77, .18); }
.pill .whole[hidden], .pill.compact .whole, .pill.ok .whole, .pill.err .whole { display: none; }
.go:hover, .more:hover, .whole:hover { background: linear-gradient(rgba(214, 232, 255, .9), rgba(182, 212, 250, .9)); }
.close:hover { background: linear-gradient(rgba(255, 226, 226, .95), rgba(246, 196, 196, .95)); color: #9b1c1c; }
.go:active, .more:active, .whole:active { background: rgba(160, 196, 242, .9); }
/* The one on a playlist's own page (video/whole.js): a click only, never dragged. */
.pill.page .go { cursor: pointer; }
.close:active { background: rgba(240, 170, 170, .95); }
.close svg { width: 10px; height: 10px; color: inherit; }
button:focus-visible { outline: 2px solid #2a78d6; outline-offset: -2px; }
.go img { width: 22px; height: 22px; flex: none; filter: drop-shadow(0 1px 1px rgba(0, 0, 0, .25)); }
.more svg { width: 12px; height: 12px; color: #3b5876; }
.compact .label { display: none; }
.compact .go { padding: 0 6px; border-start-start-radius: 8px; border-end-start-radius: 8px; }
.menu {
  position: absolute; min-width: 210px; padding: 4px; border-radius: 9px;
  background: #fbfcfe; color: #17324d; border: 1px solid rgba(23, 50, 77, .22);
  box-shadow: 0 12px 32px rgba(0, 0, 0, .35);
  font: 400 13px/1.2 "Segoe UI", system-ui, -apple-system, Roboto, sans-serif;
  display: none;
}
.menu.open { display: block; }
.menu button { display: block; width: 100%; padding: 8px 12px; border-radius: 6px; cursor: default; }
.menu button:hover, .menu button:focus-visible { background: #dceafb; outline: none; }
.menu hr { border: 0; border-top: 1px solid rgba(23, 50, 77, .12); margin: 4px 2px; }
/* The qualities: a row each, as a download's file is told (the video's title, quieter and cut to
   fit; what the row is; its size at the end), a message while it looks or when it found none,
   "Open in…" last. Scrolls when there are many. */
.picks { min-width: 240px; max-width: 460px; max-height: min(300px, 45vh); overflow: auto; overscroll-behavior: contain; }
.picks:focus { outline: none; }
.menu .pick { display: flex; align-items: baseline; gap: 16px; }
.pick .title { flex: 1 1 0; min-width: 48px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: #4a6681; margin-inline-end: -8px; }
.pick .name { overflow-wrap: anywhere; }
.pick .title + .name { flex: none; white-space: nowrap; }
.pick .size { margin-inline-start: auto; color: #4a6681; font-variant-numeric: tabular-nums; white-space: nowrap; }
/* A quality whose picture and sound come apart (ffmpeg joins them): a small tag after its name. */
.pick .joins { align-self: center; font-size: 11px; line-height: 15px; color: #4a6681; border: 1px solid #c3d1df; border-radius: 4px; padding: 0 4px; white-space: nowrap; }
/* Video / Audio tabs over the rows, when the video has both. */
.tabs { display: flex; gap: 4px; padding: 0 0 4px; }
/* Hidden ones stay hidden: "Whole playlist…" is a button, which the rule above shows. */
.tabs[hidden], .menu button[hidden] { display: none; }
.menu .tab { flex: 1 1 0; width: auto; text-align: center; font-weight: 600; color: #3b5876; border-radius: 6px 6px 0 0; border-bottom: 2px solid transparent; }
.menu .tab[aria-selected="true"] { color: #17324d; border-bottom-color: #2a78d6; }
.note { padding: 8px 12px; color: #3b5876; overflow-wrap: anywhere; }
.note .why { display: block; margin-top: 4px; font-size: 12px; color: #5a7086; }
/* The page's own qualities while the app looks: a thin line moving along the menu's top edge (it
   stays there while the rows scroll) says the list is being checked; a row picked meanwhile pulses
   until the app's list comes and it is sent. */
.picks.refining {
  background: linear-gradient(90deg, rgba(42, 120, 214, 0), rgba(42, 120, 214, .7), rgba(42, 120, 214, 0)) -40% 1px / 40% 2px no-repeat, #fbfcfe;
  animation: ddm-refine 1.1s linear infinite; }
@keyframes ddm-refine { from { background-position: -40% 1px, 0 0; } to { background-position: 140% 1px, 0 0; } }
.menu .pick.waiting { background: #dceafb; animation: ddm-wait 1s ease-in-out infinite alternate; }
@keyframes ddm-wait { from { background: #dceafb; } to { background: #b9d5f6; } }
.live { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
/* Options → Download panels → Button size: smaller or larger than the normal 34 px. */
.pill.small { height: 28px; font-size: 12px; border-radius: 8px; }
.pill.small .go img { width: 18px; height: 18px; }
.pill.small .more { padding: 0 7px; }
.pill.small .whole { padding: 0 9px; }
.pill.small .close { padding: 0 6px; }
.pill.large { height: 42px; font-size: 15px; border-radius: 11px; }
.pill.large .go { padding-inline: 10px 14px; }
.pill.large .go img { width: 28px; height: 28px; }
.pill.large .more { padding: 0 12px; }
.pill.large .whole { padding: 0 14px; }
.pill.large .more svg { width: 14px; height: 14px; }
.pill.large .close { padding: 0 10px; }
.pill.large .close svg { width: 12px; height: 12px; }
.menu.large { font-size: 15px; }
.menu.small { font-size: 12px; }
` + dark(".dark") + `@media (prefers-color-scheme: dark) {${dark(".auto")}}
@media (prefers-reduced-motion: reduce) { .pill { transition: none; transform: none; } .picks.refining, .menu .pick.waiting { animation: none; } .picks.refining { background-position: 50% 1px, 0 0; } }
`;
  const MARKUP = `
<div class="pill" part="pill">
  <button class="go" type="button">
    <img alt="" draggable="false">
    <span class="label"></span>
  </button>
  <button class="whole" type="button" hidden></button>
  <button class="more" type="button" aria-haspopup="menu" aria-expanded="false">
    <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6"
      stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4.5 6 7.5l3-3"/></svg>
  </button>
  <button class="close" type="button">
    <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6"
      stroke-linecap="round" aria-hidden="true"><path d="M2 2l6 6M8 2 2 8"/></svg>
  </button>
</div>
<div class="menu" role="menu">
  <button role="menuitem" data-act="download"></button>
  <hr>
  <button role="menuitem" data-act="hide"></button>
  <button role="menuitem" data-act="never"></button>
  <hr>
  <button role="menuitem" data-act="settings"></button>
</div>
<div class="menu picks" role="group" tabindex="-1" aria-describedby="said">
  <div class="note" id="said" role="status"></div>
  <div class="tabs" role="tablist" hidden>
    <button type="button" class="tab" role="tab" id="tab-video" aria-controls="qualities" data-tab="video"></button>
    <button type="button" class="tab" role="tab" id="tab-audio" aria-controls="qualities" data-tab="audio"></button>
  </div>
  <div class="qualities" id="qualities" role="none">
    <div class="rows" role="menu"></div>
  </div>
  <hr>
  <button data-act="all" hidden></button>
  <button data-act="list" hidden></button>
  <button data-act="window"></button>
  <div class="live" role="status" aria-live="polite"></div>
</div>`;
  parts.look = { LOGO, FALLBACK, CSS, MARKUP };
})();
