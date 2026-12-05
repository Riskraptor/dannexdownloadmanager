// The button as soon as the tab has the video's stream: a part of the download button over videos
// (video.js), made once with its context.
//
// The background tells a frame when it first sees a stream, or a player's file, loaded for it
// (`ddm-stream`: tab-media.js noteMedia, messages.js streamSeen), having asked the app already
// whether the button may show there, an answer kept for the tab. The button then shows on a video
// of the frame that plays (faded, as over one that starts by itself), and the stream's qualities
// are asked for at once (the menu has them by the click). A small player gets it too then, down
// to SMALL_W × SMALL_H, if it is the frame's only video or its biggest: an embedded player, never
// a page's thumbnails beside its own player.
(() => {
  const parts = (globalThis.__ddmVideoParts = globalThis.__ddmVideoParts || {});
  parts.soon = (ctx) => {
    const SMALL_W = 128;
    const SMALL_H = 72;
    // When the background last said this frame loaded a stream (0: never).
    let streamAt = 0;

    // May `v`, smaller than the usual least size (box `r`), have the button all the same?
    function small(v, r) {
      if (!streamAt || !(v instanceof HTMLVideoElement) || r.width < SMALL_W || r.height < SMALL_H) return false;
      let biggest = null;
      let most = 0;
      for (const o of ctx.videos) {
        const b = o.getBoundingClientRect();
        if (b.width * b.height > most) {
          most = b.width * b.height;
          biggest = o;
        }
      }
      return biggest === v;
    }

    // The background's word: a stream loaded for this frame.
    function streamSeen() {
      streamAt = Date.now();
      if (ctx.never) return;
      ctx.ask().then(() => {
        for (const v of ctx.videos) {
          if (!v.isConnected) continue;
          if (!v.paused) ctx.autoShow(v);
          if (v.readyState >= 1 && ctx.panelOpts && ctx.showsAsPlayer(v)) ctx.askAhead(v, "stream");
        }
      });
    }

    return { small, streamSeen };
  };
})();
