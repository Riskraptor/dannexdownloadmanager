// The links of every open tab, for DDM's one list (Link grabber): from the menus' Download links
// from all open tabs, or asked by DDM (its push `tabs`: read them, stop, close those taken from).
// Only web pages, only of the sites Options name (General → Customize DDM menu items...; none
// named: all of them), and never a private window's with the others'. A part of the background:
// background.js loads the parts in order, into one scope.

// ---- the links of all open tabs ----------------------------------------------------------------

// Pages read at once, and how long one may take to answer (a page still loading, a stuck one).
const TABS_AT_ONCE = 4;
const TAB_READ_MS = 8000;
// Tabs the browser put to sleep hold no page: loaded again to be read, few at once, then put back.
const SLEEPERS_AT_ONCE = 2;
const TAB_WAKE_MS = 30000;
// The readings whose tabs DDM may still ask to close.
const GATHERINGS_KEPT = 4;

let gathering = null; // {batch, stopped} while the tabs are being read
const gathered = new Map(); // batch → {tab's id: its address when it was read}
const gatheredBack = ext.storage.session
  ? Promise.resolve(ext.storage.session.get({ gathered: [] }))
      .then((v) => {
        for (const [batch, tabs] of Array.isArray(v.gathered) ? v.gathered : []) if (!gathered.has(batch)) gathered.set(batch, tabs);
      })
      .catch(() => {})
  : Promise.resolve();

async function keepGathered(batch, id, url) {
  await gatheredBack;
  gathered.set(batch, { ...gathered.get(batch), [id]: url });
  for (const old of gathered.keys()) {
    if (gathered.size <= GATHERINGS_KEPT) break;
    gathered.delete(old);
  }
  // Session storage is memory: nothing of it is written to the disk.
  if (ext.storage.session) await Promise.resolve(ext.storage.session.set({ gathered: [...gathered] })).catch(() => {});
}

// The tabs to read, in their order: web pages, in private windows or not (`incognito`), of the
// sites chosen in DDM (`sites`, as the sites left to the browser are written).
async function openTabs(incognito, sites) {
  const chosen = String(sites || "").split(/\s+/).filter(Boolean);
  const listed = (tab) => {
    const host = siteOf(tab.url).toLowerCase();
    return !chosen.length || chosen.some((p) => siteListed(host, p));
  };
  return (await ext.tabs.query({})).filter((tab) => webTab(tab) && Boolean(tab.incognito) === incognito && listed(tab));
}

// What kind of file the tab shows, run in the page: "text/html" for a page.
function shownType() {
  return document.contentType || "";
}

async function inTab(id, func, args, more = {}) {
  const [res] = await ext.scripting.executeScript({ target: { tabId: id, frameIds: [0] }, func, args, ...more });
  return res && res.result;
}

// The page in `tab` read for its links: `{links, texts}`. A tab that shows a file (a PDF, a
// picture, a film) is that file's link itself; so is one the extension may not read whose address
// names a file DDM takes.
async function readTab(tab) {
  const itself = { links: [tab.url], texts: [""] };
  const read = async (more) => {
    const type = await inTab(tab.id, shownType, [], more);
    if (type && !/html|xml/i.test(type)) return itself;
    const found = await inTab(tab.id, pageLinks, [false], more);
    if (Array.isArray(found)) return { links: found, texts: [] };
    return { links: (found && found.links) || [], texts: (found && found.texts) || [] };
  };
  try {
    return await withTimeout(read(), TAB_READ_MS);
  } catch (e) {
    try {
      // Still loading (one slow picture holds a page back): what it has so far.
      if (/no answer/.test(String(e && e.message))) return await withTimeout(read({ injectImmediately: true }), TAB_READ_MS);
    } catch {
      // As a page that can't be read.
    }
    const r = await storedRules();
    const takes = typePatterns((r && r.types) || DEFAULT_TYPES).some((p) => p.test(extensionOf(pathOf(tab.url))));
    return takes ? itself : { links: [], texts: [] };
  }
}

// A sleeping tab loaded, read and put back to sleep; with what it held, its number, which a
// browser may change as it puts a tab to sleep.
async function readSleeper(tab) {
  const loaded = new Promise((done) => {
    const over = () => {
      clearTimeout(timer);
      ext.tabs.onUpdated.removeListener(hear);
      done();
    };
    const hear = (id, change) => id === tab.id && change.status === "complete" && over();
    const timer = setTimeout(over, TAB_WAKE_MS);
    ext.tabs.onUpdated.addListener(hear);
  });
  try {
    await ext.tabs.reload(tab.id);
  } catch {
    return { links: [], texts: [], id: tab.id }; // closed meanwhile
  }
  await loaded;
  const found = await readTab(tab);
  let id = tab.id;
  try {
    const slept = await ext.tabs.discard(tab.id);
    if (slept && Number.isInteger(slept.id)) id = slept.id;
  } catch {
    // Left awake.
  }
  return { ...found, id };
}

// `read(item)` for each of `items`, `most` at once: their promises, in the items' order.
function pooled(items, most, read) {
  const waiting = [];
  let free = most;
  const next = () => {
    if (!free || !waiting.length) return;
    free--;
    waiting.shift()();
  };
  return items.map((item) =>
    new Promise((go) => {
      waiting.push(go);
      next();
    })
      .then(() => read(item))
      .finally(() => {
        free++;
        next();
      }),
  );
}

// Every open tab's links to DDM, a message for each tab as it is read (those without a link too:
// DDM's window says how far it is), in the tabs' order, the sleeping ones last. `incognito`: the
// private windows' tabs; `asked`: DDM asked, not the menu (what fails is then said there).
async function gatherTabs(incognito, asked = false) {
  if (gathering) return;
  const mine = { batch: crypto.randomUUID(), stopped: false };
  gathering = mine;
  try {
    const r = await storedRules();
    const all = await openTabs(incognito, r && r.tabSites);
    if (!all.length) {
      if (asked) await native({ links: [], tab: { batch: mine.batch, id: -1, title: "", done: 0, of: 0, closes: false } });
      else toolbarSaid("–", BADGE_GREY, "toolbar_no_tabs");
      return;
    }
    const awake = all.filter((tab) => !tab.discarded);
    const asleep = all.filter((tab) => tab.discarded);
    const none = { links: [], texts: [] };
    const reads = [
      ...pooled(awake, TABS_AT_ONCE, (tab) => (mine.stopped ? none : readTab(tab))),
      ...pooled(asleep, SLEEPERS_AT_ONCE, (tab) => (mine.stopped ? none : readSleeper(tab))),
    ];
    const tabs = [...awake, ...asleep];
    // Another DDM has its links ticked in this browser, on one page (links.js).
    const elsewhere = (await remoteTarget()) ? { links: [], texts: [] } : null;
    for (const [i, tab] of tabs.entries()) {
      // How many are left, on the toolbar button.
      flashBadge(String(tabs.length - i), BADGE_GREY, TAB_WAKE_MS + TAB_READ_MS, t("toolbar_reading_tabs"));
      const found = await reads[i].catch(() => none);
      if (mine.stopped) break;
      if (elsewhere) {
        found.links.forEach((url, k) => {
          elsewhere.links.push(url);
          elsewhere.texts.push(String(found.texts[k] || ""));
        });
        continue;
      }
      const id = Number.isInteger(found.id) ? found.id : tab.id;
      await keepGathered(mine.batch, id, tab.url);
      const message = {
        links: found.links,
        referrer: tab.url,
        cookies: await cookieHeader(tab.url, { incognito, storeId: tab.cookieStoreId }),
        private: incognito,
        tab: { batch: mine.batch, id, title: String(tab.title || "").slice(0, 300), done: i + 1, of: tabs.length, closes: port !== null },
      };
      if (found.texts.some(Boolean)) message.texts = found.texts.slice(0, found.links.length);
      const reply = await native(message);
      if (reply.ok) continue;
      mine.stopped = true;
      if (!asked) explain(reply.why);
    }
    if (elsewhere && !mine.stopped) {
      if (elsewhere.links.length) await native({ ...elsewhere, private: incognito });
      else toolbarSaid("–", BADGE_GREY, "toolbar_no_tab_links");
    }
  } finally {
    mine.stopped = true;
    gathering = null;
    if (flash && flash.title === t("toolbar_reading_tabs")) flashBadge("", BADGE_GREY, 1);
  }
}

// The tabs DDM's list was made from closed: only those of a reading made here (`batch`), still at
// the address they were read at, and not pinned. The browser itself stays open: with no other tab
// left, a new one comes first.
async function closeTabs(batch, ids) {
  await gatheredBack;
  const read = gathered.get(batch);
  if (!read || !Array.isArray(ids)) return;
  const open = await ext.tabs.query({});
  const same = (a, b) => String(a).split("#")[0] === String(b).split("#")[0];
  const close = open.filter((tab) => ids.includes(tab.id) && read[tab.id] && same(tab.url, read[tab.id]) && !tab.pinned);
  if (!close.length) return;
  if (close.length === open.length) await ext.tabs.create({});
  await ext.tabs.remove(close.map((tab) => tab.id));
}

onPortPush("tabs", async (m) => {
  const what = m.tabs || {};
  if (what.do === "close") return closeTabs(what.batch, what.tabs);
  if (what.do === "stop") {
    if (gathering && gathering.batch === what.batch) gathering.stopped = true;
    return;
  }
  // The other copy's, where there are two.
  if (what.do === "gather" && !(await copyState()).dormant) return gatherTabs(false, true);
});
