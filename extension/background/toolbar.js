// The toolbar button's right-click items for the tab under it: its video and its links, for DDM.
// The button's click itself turns taking downloads off and on (status.js); these are what the
// panel it once opened offered beside that. A part of the background: background.js loads the
// parts in order, into one scope.

// ---- the tab's video and links, from the toolbar button's menu --------------------------------

// The tab the menu was opened over, a web page's (none for the browser's own pages).
function webTab(tab) {
  return tab && Number.isInteger(tab.id) && /^https?:/i.test(String(tab.url || "")) ? tab : null;
}

// What a menu item couldn't do, said on the button for a few seconds: a sign on the badge and
// the reason in its tooltip (the item's menu is closed by then: nothing else to show it in).
function toolbarSaid(text, color, why) {
  flashBadge(text, color, 4000, t(why));
}

// The menu's first item says what it downloads from the tab in front: a playlist's or a
// channel's page is listed whole. Firefox for Android has no such menu.
const TOOLBAR_VIDEO = { playlist: "toolbar_playlist", channel: "toolbar_channel" };
// What it says now; "" while that isn't known (this script started again: the menu kept its words).
let videoItem = "";
function nameVideoItem(tab) {
  const key = TOOLBAR_VIDEO[listKind(String((tab && tab.url) || ""))] || "toolbar_video";
  if (key === videoItem || !ext.contextMenus || !ext.contextMenus.update) return;
  videoItem = key;
  try {
    // Not there (a copy standing aside, Safari): nothing to name.
    const done = ext.contextMenus.update("mdm-toolbar-video", { title: t(key) }, () => void ext.runtime.lastError);
    if (done && done.catch) done.catch(() => {});
  } catch {
    // As above.
  }
}
ext.tabs.onActivated?.addListener(({ tabId }) => {
  Promise.resolve(ext.tabs.get(tabId)).then(nameVideoItem, () => {});
});
ext.windows?.onFocusChanged?.addListener((windowId) => {
  if (windowId < 0) return;
  Promise.resolve(ext.tabs.query({ active: true, windowId })).then(([tab]) => tab && nameVideoItem(tab), () => {});
});
ext.tabs.onUpdated.addListener((id, change, tab) => {
  if (change.url && tab && tab.active) nameVideoItem(tab);
});

// The tab's video: the Download video window, as the button over a player sends it (the page's
// main stream, of every frame's, when one is known: streamMain; else the page, for yt-dlp to
// read). {ok, why}.
async function tabVideo(given) {
  const tab = webTab(given);
  if (!tab) return { ok: false, why: "no-page" };
  await mediaBack;
  // Copy-protected (#drm): said on the button, nothing sent.
  if ((media.get(tab.id) || {}).drm) {
    toolbarSaid("!", BADGE_AMBER, "toolbar_drm");
    return { ok: false, why: "drm" };
  }
  const incognito = Boolean(tab.incognito);
  const storeId = tab.cookieStoreId;
  // A page that lists videos: the list alone, not a stream some player loaded there.
  const list = Boolean(listKind(tab.url));
  const src = list ? "" : await streamFor({ tab, frameId: 0 }, null, true);
  const title = list ? "" : String(tab.title || "").slice(0, 300);
  const reply = await native({ video: true, explicit: true, url: tab.url, ...(src ? { src } : {}), ...(title ? { title } : {}), ...(await videoCookies(src || tab.url, { incognito, storeId })), private: incognito });
  if (!reply.ok && reply.why !== "options") explain(reply.why);
  return { ok: Boolean(reply.ok) };
}

// The tab's links: DDM's Link grabber, as the page's right-click menu's Download all links. {ok, why}.
async function tabLinks(given) {
  const tab = webTab(given);
  if (!tab) return { ok: false, why: "no-page" };
  const incognito = Boolean(tab.incognito);
  const storeId = tab.cookieStoreId;
  let links = [];
  let texts = [];
  try {
    const [res] = await ext.scripting.executeScript({ target: { tabId: tab.id, frameIds: [0] }, func: pageLinks, args: [false] });
    // pageLinks: `{ links, texts }` (it was read as a list of addresses: none ever came).
    const found = res && res.result;
    if (Array.isArray(found)) links = found;
    else if (found && Array.isArray(found.links)) {
      links = found.links;
      texts = Array.isArray(found.texts) ? found.texts : [];
    }
  } catch {
    // A page extensions may not read.
  }
  if (!links.length) {
    toolbarSaid("–", BADGE_GREY, "toolbar_no_links");
    return { ok: false, why: "no-links" };
  }
  // One page's links, as the right-click menu sends them: the page they came from (each
  // link's referrer), its cookies, the words shown for each.
  const message = { links, referrer: tab.url, cookies: await cookieHeader(tab.url, { incognito, storeId }), private: incognito };
  if (texts.some(Boolean)) message.texts = texts.slice(0, links.length);
  const reply = await native(message);
  if (!reply.ok) explain(reply.why);
  return { ok: Boolean(reply.ok) };
}
