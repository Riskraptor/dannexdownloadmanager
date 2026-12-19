// Dannex Download Manager's link watcher (a content script, in every page and frame):
//  - a link clicked with Options' keys for it held (Options → General → Keys...; Alt unless changed)
//    is the browser's to download: background.js leaves its download alone;
//  - a link clicked with Options' keys to force it held (Ctrl+Alt unless changed; Command+Option on
//    a Mac) goes to DDM whatever its type, as Download with DDM in the right-click menu does: the
//    page and the browser do nothing else with the click (message `force`);
//  - a link clicked with Options' keys to take the file it leads to (none unless chosen) is
//    followed as usual (a file host's page, its countdown), and the first file the click leads to
//    is DDM's whatever its type, and only that one (message `take`: the background watches the
//    tab for it); the page itself, its scripts, styles and pictures never are;
//  - a download a button, a form or a page's script starts (no link names it) follows the same
//    keys: a press with them held (message `press`), or the keys held as the download comes
//    (message `keys`, told as they change), leaves it to the browser, or makes it DDM's;
//  - a plain click on a magnet link is DDM's while DDM is the one to open them (Torrent settings):
//    offered to the app (message `magnet`), whatever program the system would give it to; if the
//    app doesn't take it, the click goes on as if never held;
//  - Safari only: it has no downloads API, so background.js can't take a download from the
//    browser. The click on a link to a file type Options lists is held here instead and offered
//    to the app (message `link`); if the app doesn't take it, the click goes on as if never held.
(() => {
  // One watcher per page: a copy cut off from the extension (after an update) gives way.
  const prev = globalThis.__mdmPage;
  if (prev && typeof prev === "object" && prev.alive()) return;
  if (prev && typeof prev.stop === "function") prev.stop();
  const ext = globalThis.browser ?? globalThis.chrome;
  const SAFARI = Boolean(ext.runtime.getManifest?.().browser_specific_settings?.safari);
  // A Mac: Options' Ctrl is the Command key there (a Control-click is the secondary click, and the
  // browsers give Command what Ctrl does elsewhere: a new tab).
  const nav = globalThis.navigator || {};
  const MAC = /^Mac/i.test(nav.platform || "") || /^mac/i.test((nav.userAgentData && nav.userAgentData.platform) || "");
  // The top frame asks for fresh rules; the page's frames go by the same stored copy.
  let top = true;
  try {
    top = globalThis.top === globalThis.window;
  } catch {
    top = false; // another site's frame
  }

  const tell = (message) => {
    try {
      return ext.runtime.sendMessage(message).catch(() => null);
    } catch {
      // The extension was updated or removed since this page loaded: nothing to tell.
      return Promise.resolve(null);
    }
  };

  // ---- the rules, as background.js keeps them: the keys; Safari's file types -----------------

  // The combinations Options offers (mdm_ipc::capture::KEY_CHOICES), "" none.
  const KEY_CHOICES = ["", "alt", "ctrl", "shift", "ctrl+alt", "alt+shift", "ctrl+shift", "ctrl+alt+shift"];
  // {prevent, force, take}: before the rules are known (or from an app before Keys...), Alt leaves
  // a link to the browser, as it always did, and nothing forces or takes one.
  let keys = { prevent: "alt", force: "", take: "" };
  let patterns = [];
  let magnets = false;
  const learn = (rules) => {
    const k = rules && rules.keys && typeof rules.keys === "object" ? rules.keys : null;
    const choice = (c) => (KEY_CHOICES.includes(c) ? c : "");
    keys = k ? { prevent: choice(k.prevent), force: choice(k.force), take: choice(k.take) } : { prevent: "alt", force: "", take: "" };
    if (keys.force === keys.prevent) keys.force = "";
    if (keys.take === keys.prevent || keys.take === keys.force) keys.take = "";
    magnets = Boolean(rules && rules.capture && rules.magnets);
    // As background.js typePatterns reads the list: names separated by spaces, `*` any run.
    patterns =
      SAFARI && rules && rules.capture
        ? String(rules.types || "")
            .split(/\s+/)
            .filter(Boolean)
            .map((t) => new RegExp("^" + t.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$", "i"))
        : [];
  };
  const onStorage = (changes, area) => {
    if (area === "local" && changes.rules) learn(changes.rules.newValue);
  };
  try {
    ext.storage.local.get({ rules: null }).then((v) => learn(v.rules), () => {});
    ext.storage.onChanged.addListener(onStorage);
  } catch {
    // Cut off from the extension already: Alt only.
  }
  // The rules refreshed when old (keys changed in Options apply at the next click). Safari's
  // background script sees no downloads, so nothing else would ask the app for them there.
  if (top || SAFARI) tell({ type: "rules" });

  // The keys held for a click, as Options names them ("ctrl+alt"); "?" with one Options has no name
  // for (Windows' key, a Mac's Control).
  const held = (e) => {
    if (MAC ? e.ctrlKey : e.metaKey) return "?";
    const on = [MAC ? e.metaKey : e.ctrlKey, e.altKey, e.shiftKey];
    return ["ctrl", "alt", "shift"].filter((_, i) => on[i]).join("+");
  };

  // The file type a link leads to: its `download` name's, else its path's last name's.
  const typeOf = (a) => {
    let name = a.getAttribute("download") || "";
    if (!name) {
      try {
        name = new URL(a.href).pathname;
      } catch {
        return "";
      }
      // `Report%2Ezip`: as the file will be called, where the address decodes.
      try {
        name = decodeURIComponent(name);
      } catch {}
    }
    const base = name.split("/").pop() || "";
    const dot = base.lastIndexOf(".");
    return dot > 0 ? base.slice(dot + 1) : "";
  };

  // `type`: "link", or "magnet".
  const hold = (e, a, type) => {
    e.preventDefault();
    // The `download` name, when the link has one: the app's rules decide by it, as page.js did.
    const name = a.getAttribute("download") || "";
    tell({ type, url: a.href, ...(name ? { name } : {}) }).then((reply) => {
      if (reply && reply.taken) return;
      // Not the app's (Options, an excluded site, DDM not running): the click as it was, its
      // Cmd/Shift/Ctrl too (a new tab or window stays one). This one isn't trusted, so `note`
      // leaves it alone.
      const keys = { ctrlKey: e.ctrlKey, metaKey: e.metaKey, shiftKey: e.shiftKey };
      try {
        a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ...keys }));
      } catch {
        a.click();
      }
    });
  };

  // Forced to DDM: neither the page's own handling of the click (a script that would open
  // something else) nor the browser's (the tab Ctrl opens) happens. The link's `download` name
  // goes with it.
  const force = (e, a) => {
    e.preventDefault();
    e.stopPropagation();
    const name = a.getAttribute("download") || "";
    tell({ type: "force", url: a.href, ...(name ? { name } : {}) });
  };

  // Once the background knows of the click (`type`), it goes on as a plain one (the page's own
  // handling, the browser's), without the keys the browser would act on (Alt's download of the
  // link itself, Shift's window, Ctrl's tab).
  const follow = (e, a, type) => {
    e.preventDefault();
    e.stopPropagation();
    const target = e.target;
    tell({ type, url: a.href }).then(() => {
      try {
        target.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, view: globalThis.window }));
      } catch {
        a.click();
      }
    });
  };

  // Which of Options' keys `k` is ("prevent", "force", "take"), or "".
  const whichKeys = (k) => (!k ? "" : k === keys.prevent ? "prevent" : k === keys.force ? "force" : k === keys.take ? "take" : "");

  // The keys held now, as the background keeps them for a download a button, a form or a script
  // starts (none names its file here): told when they become, or stop being, one of Options'
  // (a key up, the page left: "").
  let told = "";
  const tellHeld = (what) => {
    if (what === told) return;
    told = what;
    tell({ type: "keys", held: what });
  };
  const onKey = (e) => {
    if (e.isTrusted) tellHeld(whichKeys(held(e)));
  };
  const onLeave = (e) => {
    if (e.target === globalThis.window) tellHeld("");
  };
  const onVisible = () => {
    if (document.visibilityState !== "visible") tellHeld("");
  };

  const note = (e) => {
    if (!e.isTrusted || !(e.target instanceof Element)) return;
    const a = e.target.closest("a[href], area[href]");
    // A press with Options' keys on what isn't a link (a button, a form's, a script's element):
    // the download it starts next is taken, or left, as a link's would be.
    if (!a) {
      const what = whichKeys(held(e));
      if (what && e.button === 0) tell({ type: "press", held: what });
      return;
    }
    const k = held(e);
    // The primary button only (a middle click opens a tab, as it always does). FTP too: browsers
    // no longer download it, DDM does.
    if (keys.force && k === keys.force && e.type === "click" && e.button === 0 && /^(?:(?:https?|ftps?|ftpes):|magnet:\?)/i.test(a.href)) {
      return force(e, a);
    }
    // A click with any key held stays the browser's.
    if (magnets && !k && e.type === "click" && e.button === 0 && !e.defaultPrevented && /^magnet:\?/i.test(a.href)) return hold(e, a, "magnet");
    if (!/^https?:/i.test(a.href)) return;
    // The file this click leads to is DDM's: the tab is watched for it first, and the background
    // takes the first file it leads to.
    if (keys.take && k === keys.take && e.type === "click" && e.button === 0) return follow(e, a, "take");
    if (keys.prevent && k === keys.prevent) {
      // With Alt, Chromium would save whatever the link answers with, a site's bot check too, and
      // Firefox do nothing: the link is followed, and the file it leads to is the browser's.
      if (e.altKey && e.type === "click" && e.button === 0) return follow(e, a, "bypass");
      tell({ type: "bypass", url: a.href });
      return;
    }
    // Safari: a plain click (or Cmd/Shift: a link opened elsewhere is held the same).
    if (SAFARI && e.type === "click" && e.button === 0 && patterns.length) {
      const type = typeOf(a);
      if (type && patterns.some((p) => p.test(type))) hold(e, a, "link");
    }
  };
  addEventListener("click", note, true);
  addEventListener("auxclick", note, true);
  addEventListener("keydown", onKey, true);
  addEventListener("keyup", onKey, true);
  addEventListener("blur", onLeave);
  addEventListener("visibilitychange", onVisible, true);
  globalThis.__mdmPage = {
    alive: () => Boolean(ext.runtime?.id),
    stop: () => {
      removeEventListener("click", note, true);
      removeEventListener("auxclick", note, true);
      removeEventListener("keydown", onKey, true);
      removeEventListener("keyup", onKey, true);
      removeEventListener("blur", onLeave);
      removeEventListener("visibilitychange", onVisible, true);
      try {
        ext.storage.onChanged.removeListener(onStorage);
      } catch {
        // Cut off already.
      }
    },
  };
})();
