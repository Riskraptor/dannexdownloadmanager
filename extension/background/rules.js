// The rules (Options in the app), kept in storage between the browser's stops, and the downloads
// left to the browser. A part of the background: background.js loads the parts in order, into one
// scope.

// ---- the rules: Options in the app, kept here between the browser's stops ------------------

// {types, capture, captureOff, excludedSites, excludedAddresses, opened, minKb, keys, menu, magnets, store, at};
// null until first asked. `captureOff`: why `capture` is false (a host before #208 doesn't say).
// `keys`: Options → General → Keys... ({prevent, force, take}, page.js holds a click by them); `menu`:
// the right-click items to show (Customize DDM menu items, MENUS' names). `magnets`: DDM is the one
// to open magnet links (Torrent settings), so a click on one in a page is its own (page.js).
let rules = null;

async function storedRules() {
  if (!rules) rules = (await ext.storage.local.get({ rules: null })).rules;
  return rules;
}

// The key combinations Options offers (mdm_ipc::capture::KEY_CHOICES), "" none.
const KEY_CHOICES = ["", "alt", "ctrl", "shift", "ctrl+alt", "alt+shift", "ctrl+shift", "ctrl+alt+shift"];
// Options' defaults: Alt leaves a link to the browser, Ctrl+Alt has DDM take any link.
const DEFAULT_KEYS = { prevent: "alt", force: "ctrl+alt", take: "" };

// The keys the host said, each one Options offers (the same for both: the browser's). A host
// before Keys... says none: Alt leaves a link to the browser, as it always did, and nothing forces.
function keysOf(said) {
  if (!said || typeof said !== "object") return { prevent: "alt", force: "", take: "" };
  const prevent = KEY_CHOICES.includes(said.prevent) ? said.prevent : "";
  const force = KEY_CHOICES.includes(said.force) && said.force !== prevent ? said.force : "";
  const take = KEY_CHOICES.includes(said.take) && said.take !== prevent && said.take !== force ? said.take : "";
  return { prevent, force, take };
}

// The extension's options page: Options → General → Keys... chosen there. Kept at once (page.js
// goes by them from the next click) and told to DDM, whose Options keep them; keys chosen twice
// keep their first meaning, as DDM keeps them.
async function setKeys(m) {
  const keys = keysOf({ prevent: m.prevent, force: m.force, take: m.take });
  const r = (await storedRules()) || { types: DEFAULT_TYPES, capture: true, excludedSites: "", excludedAddresses: [], opened: false, minKb: 0, menu: MENU_NAMES, at: 0 };
  rules = { ...r, keys };
  await ext.storage.local.set({ rules });
  const reply = await native({ setKeys: keys });
  return { ok: Boolean(reply.ok), keys };
}

// One question at a time: callers meanwhile get its answer.
let asking = null;
// When a page (page.js) or the window's focus last had them asked for.
let rulesAskedAt = 0;
function refreshRules() {
  asking = asking || askRules().finally(() => (asking = null));
  return asking;
}

// The rules asked again when older than `ms` (and not asked in that time): a page that loads
// (PAGE_RULES_MS), the browser's window getting the focus back (FOCUS_RULES_MS: from DDM's Options,
// where they may have changed). Once a minute otherwise, at a download (`currentRules`). Never on
// the open port (port.js): DDM says when they change, and they are asked then.
const PAGE_RULES_MS = 15000;
const FOCUS_RULES_MS = 5000;
async function freshRules(ms) {
  if (rulesLive()) return;
  const r = await storedRules();
  if ((!r || Date.now() - r.at > ms) && Date.now() - rulesAskedAt > ms) {
    rulesAskedAt = Date.now();
    refreshRules().catch(() => {});
  }
}

async function askRules() {
  const reply = await native({ rules: true });
  if (reply.ok && typeof reply.types === "string") {
    rules = {
      types: reply.types,
      capture: reply.capture !== false,
      captureOff: typeof reply.captureOff === "string" ? reply.captureOff : "",
      excludedSites: reply.excludedSites || "",
      excludedAddresses: Array.isArray(reply.excludedAddresses) ? reply.excludedAddresses : [],
      opened: reply.opened !== false,
      minKb: Number(reply.minKb) || 0,
      keys: keysOf(reply.keys),
      // A host before Customize DDM menu items says none: all it knows.
      menu: Array.isArray(reply.menu) ? MENU_NAMES.filter((n) => reply.menu.includes(n)) : FIRST_MENU,
      // The sites whose open tabs are read for their links ("": every page's); none from an older
      // DDM, which would take each tab's for a page's.
      ...(typeof reply.tabSites === "string" ? { tabSites: reply.tabSites } : {}),
      magnets: reply.magnets === true,
      // The Chrome Web Store's page once its listing is public (`storeOffer`); none from an
      // older DDM, or before.
      store: typeof reply.store === "string" ? reply.store : "",
      // The sites whose own API answers are read for their videos (page-data.js); none from an
      // older DDM.
      pageData: pageDataOf(reply.pageData),
      at: Date.now(),
    };
    await ext.storage.local.set({ rules });
    await syncOpenedRule();
    await syncMenus();
    // The toolbar button follows DDM's Options too (off there: OFF).
    await showStatus();
    return rules;
  }
  // No DDM on this computer, another one chosen (or, on a phone, Dannex for Android: phone.js):
  // the app's default file types (the browser keeps the files it would open), its default keys
  // and every right-click item.
  if ((await remoteTarget()) || (await phoneApp())) {
    rules = { types: DEFAULT_TYPES, capture: true, excludedSites: "", excludedAddresses: [], opened: false, minKb: 0, keys: DEFAULT_KEYS, menu: MENU_NAMES, tabSites: "", at: Date.now() };
    // Kept as the app's are: page.js holds links by the stored copy.
    await ext.storage.local.set({ rules });
    await syncMenus();
    return rules;
  }
  return null;
}

// The rules to decide by now: the stored ones at once (refreshed meanwhile once a minute old;
// the host checks every offer again), else asked. None while the host can't be reached: then
// the browser keeps everything.
async function currentRules() {
  const r = await storedRules();
  const { why } = await readStatus();
  if (!r || (why && why !== "update-app")) return refreshRules();
  if (Date.now() - r.at > 60000 && !rulesLive()) refreshRules();
  return r;
}

// Options changed in DDM (the open port says so as it happens), or the port opened (again: they
// may have changed while it was closed): asked now.
onPortPush("rules", () => refreshRules());
onPortOpen(() => refreshRules());

function typePatterns(list) {
  return list
    .split(/\s+/)
    .filter(Boolean)
    .map((t) => new RegExp("^" + t.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$", "i"));
}

function extensionOf(name) {
  const base = name.split(/[\\/]/).pop() || "";
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(dot + 1) : "";
}

// An excluded site as it is compared: without its scheme, port, path, last dot and the `*.` of its
// subdomains, lower case. Stars and dots alone (`*.`, left from a name half typed) name no site,
// never every one: "".
function siteBase(raw) {
  const p = raw.trim().toLowerCase().replace(/^[a-z]+:\/\//, "").split("/")[0].replace(/:\d*$/, "").replace(/\.+$/, "");
  const base = p.startsWith("*.") ? p.slice(2) : p;
  return /[\p{L}\p{N}]/u.test(base) ? base : "";
}

// As the app matches them (mdm_ipc::capture::site_listed): `example.com` and `*.example.com` are
// both the site and its subdomains, any other `*` any run of characters; an address pattern's
// `*` too.
function siteListed(host, pattern) {
  const base = siteBase(pattern);
  if (!base) return false;
  // Each of the host's own names from the whole one up: www.example.com, example.com, com.
  const names = host.replace(/\.+$/, "").split(".");
  return names.some((_, i) => {
    const name = names.slice(i).join(".");
    return base.includes("*") ? wildcard(base, name) : name === base;
  });
}

function wildcard(pattern, text) {
  const re = new RegExp("^" + pattern.toLowerCase().split("*").map((s) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*") + "$");
  return re.test(text.toLowerCase());
}

// An address pattern with a scheme is the whole address; without one, the rest after it.
function addressMatches(pattern, url) {
  const p = pattern.trim();
  if (!p) return false;
  return wildcard(p, p.includes("://") ? url : url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, ""));
}

// Whether `url` is on a site Options leave to the browser.
function siteExcluded(r, url) {
  const host = siteOf(url).toLowerCase();
  return Boolean(host) && r.excludedSites.split(/\s+/).some((p) => p && siteListed(host, p));
}

// Which of Options' lists leaves `url` to the browser: "site", "address", or "" (neither).
function excludedBy(r, url) {
  if (!siteOf(url) || siteExcluded(r, url)) return "site";
  if (r.excludedAddresses.some((p) => addressMatches(p, url))) return "address";
  return "";
}

// ---- downloads left to the browser: why, for the status page and DDM's log (#208) ----------

// A host's refusal by Options names the rule (`declined`); one before #208 says it only in its
// error text, by the rule's Rust name (mdm_ipc::capture::Declined).
const DECLINED_NAMES = {
  IntegrationOff: "integration-off",
  Browser: "browser",
  FileType: "file-type",
  Site: "site",
  PageSite: "page-site",
  Address: "address",
  Small: "small",
};
function declinedOf(reply) {
  if (typeof reply.declined === "string" && reply.declined) return reply.declined;
  const m = /left to the browser by Options \((\w+)\)/.exec(String(reply.error || ""));
  return (m && DECLINED_NAMES[m[1]]) || "";
}

function siteOf(url) {
  try {
    return new URL(url).hostname;
  } catch {
    return "";
  }
}

// The last download left to the browser by Options (or because the extension may not read the
// site): kept for the status page ({why, name, site, at}; a private window's without its name or
// site), and, when the extension decided alone (`told` false), told to the host for DDM's log.
// The host logs its own refusals itself. A download taken later clears it.
async function noteLeft(why, name, url, incognito, told) {
  const declined = incognito ? { why, name: "", site: "", at: Date.now() } : { why, name, site: siteOf(url), at: Date.now() };
  await ext.storage.local.set({ declined });
  if (told) return;
  // Under a key of its own, with no address: an older host refuses it as one it can't
  // download, and hands nothing over.
  await native({ declined: { why, name: declined.name, site: declined.site }, ...(incognito ? { private: true } : {}) });
}
