// Dannex's own script in the pages of its browser (and their frames): tells the app which videos,
// sounds, subtitles and files the page holds, and hides what the shield says to hide. It reads the
// page and answers nobody but the app; it changes nothing but the shield's own style sheet. A file
// the page makes itself is handed over piece by piece, as the app asks for it.
(function () {
  "use strict";
  var app = window.ddmPage;
  if (!app || app.begun) return;
  app.begun = true;

  function tell(o) {
    try { app.postMessage(JSON.stringify(o)); } catch (e) { /* the app has gone from this page */ }
  }

  // ---- what there is to save ----------------------------------------------------------------

  var FILE = /\.(mp4|m4v|mkv|webm|mov|avi|mpe?g|3gp|flv|wmv|ogv|mp3|m4a|aac|og[ga]|opus|flac|wav|wma|m3u8|mpd|srt|vtt|ass|ssa|apks?|xapk|zip|rar|7z|t?gz|tar|bz2|xz|zst|iso|img|exe|msi|dmg|deb|rpm|appimage|pdf|epub|mobi|azw3|docx?|xlsx?|pptx?|od[tsp]|rtf|csv|torrent|jar|psd|cb[zr])$/i;
  var told = new Set();

  function absolute(u) {
    try { return new URL(u, document.baseURI).href; } catch (e) { return ""; }
  }

  function add(list, u, more) {
    var url = u ? absolute(u) : "";
    if (!/^https?:/i.test(url) || url.length > 16000) return;
    var key = url + "|" + (more.d || "") + "|" + (more.h || "") + "|" + (more.p ? 1 : 0);
    if (told.has(key) || told.size > 3000) return;
    told.add(key);
    more.u = url;
    list.push(more);
  }

  function name(el) {
    var t = el.getAttribute("title") || el.getAttribute("aria-label") || "";
    return (t || document.title || "").slice(0, 200);
  }

  function player(list, el) {
    var sound = el.tagName === "AUDIO";
    var src = el.currentSrc || el.src || "";
    var more = {
      p: true, k: sound ? "audio" : "video", n: name(el),
      d: isFinite(el.duration) && el.duration > 0 ? Math.round(el.duration) : 0,
      // The quality's own number: the shorter side, of an upright video too.
      h: Math.min(el.videoWidth || 0, el.videoHeight || 0),
      i: el.poster ? absolute(el.poster) : ""
    };
    // What an unseen, silent loop plays is decoration: listed, but not as the page's player.
    if (!sound && el.muted && el.loop && !el.controls) more.p = false;
    if (/^blob:/i.test(src)) tell({ t: "pieces" });
    else add(list, src, more);
    el.querySelectorAll("source[src]").forEach(function (s) {
      add(list, s.getAttribute("src"), { k: more.k, n: more.n, m: s.type || "", i: more.i, h: +s.getAttribute("size") || +s.getAttribute("res") || 0 });
    });
    el.querySelectorAll("track[src]").forEach(function (t) {
      if (t.kind === "metadata" || t.kind === "chapters") return;
      add(list, t.getAttribute("src"), { k: "subtitles", n: ((t.label || t.srclang || "") + " " + document.title).trim().slice(0, 200) });
    });
  }

  function look() {
    if (!document.body) return;
    var list = [];
    document.querySelectorAll("video, audio").forEach(function (el) { player(list, el); });
    document.querySelectorAll("meta[property='og:video'], meta[property='og:video:url'], meta[property='og:video:secure_url'], meta[property='og:audio'], meta[name='twitter:player:stream']").forEach(function (m) {
      var u = m.getAttribute("content") || "";
      var path = u.split(/[?#]/)[0];
      if (FILE.test(path)) add(list, u, { n: document.title.slice(0, 200) });
    });
    var links = document.querySelectorAll("a[href]");
    for (var i = 0; i < links.length && i < 5000 && list.length < 300; i++) {
      var a = links[i];
      if (!a.hasAttribute("download") && !FILE.test(a.pathname || "")) continue;
      if (!/^https?:$/.test(a.protocol)) continue;
      add(list, a.href, { k: a.hasAttribute("download") && !FILE.test(a.pathname || "") ? "file" : "", n: (a.getAttribute("download") || a.textContent || "").trim().replace(/\s+/g, " ").slice(0, 200) });
    }
    if (list.length) tell({ t: "found", list: list });
  }

  // ---- what the shield hides -----------------------------------------------------------------

  // Whether the shield is up for this page (the app says so in its first answer).
  var shield = false;
  var sheet = null;
  var names = new Set();

  function hide(selectors) {
    if (!sheet) {
      // A sheet of rules, not words in a <style>: a page's own policy on styles doesn't bar it.
      try {
        sheet = new CSSStyleSheet();
        document.adoptedStyleSheets = Array.prototype.slice.call(document.adoptedStyleSheets).concat([sheet]);
      } catch (e) {
        var s = document.createElement("style");
        (document.head || document.documentElement).appendChild(s);
        sheet = s.sheet;
      }
    }
    if (!sheet) return;
    // One rule each: a selector this phone's engine doesn't know spoils only itself.
    selectors.split("\n").forEach(function (one) {
      if (!one) return;
      try { sheet.insertRule(one + "{display:none!important}", sheet.cssRules.length); } catch (e) { /* unknown here */ }
    });
  }

  function gather(root, classes, ids) {
    var all = root.querySelectorAll ? root.querySelectorAll("[class],[id]") : [];
    function one(el) {
      if (el.id && typeof el.id === "string" && !names.has("#" + el.id) && el.id.length < 200) { names.add("#" + el.id); ids.push(el.id); }
      if (el.classList) el.classList.forEach(function (c) {
        if (!names.has(c) && c.length < 200) { names.add(c); classes.push(c); }
      });
    }
    if (root.nodeType === 1) one(root);
    for (var i = 0; i < all.length; i++) one(all[i]);
  }

  function ask(roots) {
    if (names.size > 50000) return;
    var classes = [], ids = [];
    roots.forEach(function (r) { gather(r, classes, ids); });
    for (var i = 0; i < Math.max(classes.length, ids.length); i += 4000) {
      tell({ t: "names", u: location.href, c: classes.slice(i, i + 4000).join("\n"), i: ids.slice(i, i + 4000).join("\n") });
    }
  }

  app.onmessage = function (e) {
    var o;
    try { o = JSON.parse(e.data); } catch (x) { return; }
    if (o.t === "wide") { wide(); return; }
    if (o.t === "give") { give(o.k, o.u); return; }
    if (o.t === "next") { next(o.k); return; }
    if (o.t === "drop") { delete giving[o.k]; return; }
    if (o.t === "hide") {
      hide(o.s);
      // The names are told only to a shield that is up here.
      if (o.more) { shield = true; if (document.body) ask([document]); }
    }
  };
  tell({ t: "start", u: location.href });

  // A site asked for its desktop pages: laid out as on a computer's screen, not a phone's.
  function wide() {
    if (!document.head) { document.addEventListener("DOMContentLoaded", wide, { once: true }); return; }
    var m = document.querySelector("meta[name=viewport]");
    if (!m) {
      m = document.createElement("meta");
      m.name = "viewport";
      document.head.appendChild(m);
    } else if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", wide, { once: true });
    }
    m.content = "width=1120";
  }

  // ---- files the page made itself --------------------------------------------------------------

  var PIECE = 768 * 1024;
  var giving = {};
  // Files whose link was just clicked, by address: many pages take the address back at once.
  var clicked = {};

  function fetched(u) {
    return new Promise(function (done) { done(fetch(u)); }).then(function (r) { return r.blob(); });
  }

  function give(k, u) {
    (clicked[u] || fetched(u)).then(function (b) {
      giving[k] = { file: b, at: 0 };
      tell({ t: "size", k: k, z: b.size });
    }).catch(function () { tell({ t: "broken", k: k }); });
  }

  function next(k) {
    var g = giving[k];
    if (!g) { tell({ t: "broken", k: k }); return; }
    var part = g.file.slice(g.at, g.at + PIECE);
    var reader = new FileReader();
    reader.onload = function () {
      g.at += part.size;
      var last = g.at >= g.file.size;
      if (last) delete giving[k];
      tell({ t: "piece", k: k, d: part.size ? reader.result.slice(reader.result.indexOf(",") + 1) : "", e: last });
    };
    reader.onerror = function () { delete giving[k]; tell({ t: "broken", k: k }); };
    reader.readAsDataURL(part);
  }

  // ---- when to look ----------------------------------------------------------------------------

  var fresh = [], later = 0;

  function soon(node) {
    if (node && shield && fresh.length < 500) fresh.push(node);
    if (later) return;
    later = setTimeout(function () {
      later = 0;
      var nodes = fresh;
      fresh = [];
      if (shield && nodes.length) ask(nodes);
      look();
    }, 400);
  }

  function begin() {
    if (shield) ask([document]);
    look();
    new MutationObserver(function (changes) {
      for (var i = 0; i < changes.length; i++) {
        var c = changes[i];
        if (c.type === "attributes") { soon(null); continue; }
        for (var j = 0; j < c.addedNodes.length; j++) if (c.addedNodes[j].nodeType === 1) soon(c.addedNodes[j]);
      }
    }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["src", "href"] });
  }

  ["loadedmetadata", "play", "durationchange"].forEach(function (kind) {
    document.addEventListener(kind, function () { soon(null); }, true);
  });
  document.addEventListener("encrypted", function () { tell({ t: "locked" }); }, true);
  // A file a page makes itself has its name on the link that gives it.
  document.addEventListener("click", function (e) {
    var a = e.target && e.target.closest ? e.target.closest("a[download]") : null;
    if (!a || !/^(blob|data):/i.test(a.href)) return;
    tell({ t: "name", u: a.href.slice(0, 2000), n: (a.getAttribute("download") || "").slice(0, 200) });
    if (/^blob:/i.test(a.href) && Object.keys(clicked).length < 4) {
      var u = a.href;
      clicked[u] = fetched(u);
      clicked[u].catch(function () { /* asked for again when the app wants it */ });
      setTimeout(function () { delete clicked[u]; }, 15000);
    }
  }, true);

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", begin, { once: true });
  else begin();
  window.addEventListener("load", look, { once: true });
})();
