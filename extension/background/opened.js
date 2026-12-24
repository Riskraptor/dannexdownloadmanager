// Files the browser would open itself (a PDF, an MP3), made downloads. A part of the background:
// background.js loads the parts in order, into one scope.

// ---- files the browser would open itself (a PDF, an MP3): made downloads -----------------

// Options → General in the app: also take the listed types the browser shows or plays when a
// link leads to one. Chromium: a session rule marks such answers as attachments, so they come
// down the download path above (where the rules and Alt apply). Firefox: taken from the answer
// as a download is (`headersReceived`), else it opens.
const OPENED = {
  PDF: ["application/pdf"],
  MP3: ["audio/mpeg", "audio/mp3"],
  MP4: ["video/mp4"],
  M4A: ["audio/mp4", "audio/x-m4a"],
  M4V: ["video/x-m4v"],
  OGG: ["audio/ogg"],
  OGV: ["video/ogg"],
  WAV: ["audio/wav", "audio/x-wav", "audio/wave"],
  AAC: ["audio/aac"],
  MOV: ["video/quicktime"],
  TIF: ["image/tiff"],
  TIFF: ["image/tiff"],
  WMA: ["audio/x-ms-wma"],
  WMV: ["video/x-ms-wmv"],
  AVI: ["video/x-msvideo", "video/avi"],
  MKV: ["video/x-matroska"],
};
const OPENED_RULE = 1;
// The allow rules (excluded sites with a `*` inside, excluded addresses, files only their page
// can use) follow it.
const OPENED_ALLOW = 2;
// At most this many: their ids run from OPENED_ALLOW (below capture.js's TAKE_RULE, 900).
const OPENED_ALLOWS = 500;
// An answer that is a download already, with its server's own name for it: never set again, which
// would drop that name.
const IS_ATTACHMENT = { header: "content-disposition", values: ["attachment*"] };
let openedTypes = [];
// The start's first reading of the rules (`openedTypes` set from them), set where this script
// starts. A Firefox page load can be what wakes this script: its answer waits for it, else a PDF
// or an MP3 Options take was left to open in the browser at the first click after a while idle.
let openedReady = Promise.resolve();

// Options' excluded sites as the rules need them, read as `siteListed` reads them: a site with its
// subdomains is a rule's domain condition (as the browser writes a host: no port, punycode), one
// with another `*` an expression.
function excludedHosts() {
  const domains = [];
  const wild = [];
  for (const raw of ((rules && rules.excludedSites) || "").split(/\s+/)) {
    const base = siteBase(raw);
    if (!base) continue;
    if (base.includes("*")) {
      wild.push(base);
      continue;
    }
    try {
      const host = new URL(`http://${base}`).hostname;
      if (host && !domains.includes(host)) domains.push(host);
    } catch {
      // Not a site.
    }
  }
  return { domains, wild };
}

function openedMimes(r) {
  if (!r || !r.capture || !r.opened) return [];
  const patterns = typePatterns(r.types);
  return [...new Set(Object.entries(OPENED).flatMap(([type, m]) => (patterns.some((p) => p.test(type)) ? m : [])))];
}

// Options' excluded address pattern (`*` any run of characters; without a scheme, the address after
// it) as a rule's regular expression, read as `addressMatches` reads it.
function addressRegex(pattern) {
  const p = String(pattern).trim().toLowerCase();
  if (!p) return null;
  const body = p
    .split("*")
    .map((s) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&"))
    .join(".*");
  return p.includes("://") ? `^${body}$` : `^[a-z][a-z0-9+.-]*://${body}$`;
}

// One update at a time: two at once (the start's, a pause from the options page) each read the rules
// before either wrote, and the later one's could fail and leave the earlier one's in place.
let openedWork = Promise.resolve();
function syncOpenedRule() {
  openedWork = openedWork.then(syncOpenedRuleNow, syncOpenedRuleNow);
  return openedWork;
}

async function syncOpenedRuleNow() {
  const { paused } = await ext.storage.local.get({ paused: false });
  const { why } = await readStatus();
  // Off, DDM not reached, or this copy standing aside (the other copy keeps its own rule).
  const aside = (await copyState()).dormant;
  const off = paused || aside || (why && why !== "update-app") || !(FIREFOX || HEADER_RULES);
  openedTypes = off ? [] : openedMimes(rules);
  const dnr = ext.declarativeNetRequest;
  if (FIREFOX || !dnr || !dnr.updateSessionRules) return;
  const hosts = excludedHosts();
  const rule = {
    id: OPENED_RULE,
    priority: 1,
    action: {
      type: "modifyHeaders",
      responseHeaders: [{ header: "content-disposition", operation: "set", value: "attachment" }],
    },
    condition: {
      resourceTypes: PAGE_LOADS,
      responseHeaders: [{ header: "content-type", values: openedTypes.map((m) => `${m}*`) }],
      excludedResponseHeaders: [IS_ATTACHMENT],
      // Options' excluded sites keep opening in the browser, and the files their pages lead to on
      // another server.
      ...(hosts.domains.length ? { excludedRequestDomains: hosts.domains, excludedInitiatorDomains: hosts.domains } : {}),
    },
  };
  const esc = (h) => h.split("*").map((s) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join("[^/]*");
  // Options' excluded addresses keep opening too: the extension leaves them to the browser, which
  // would otherwise save the file the rule made an attachment instead of showing it; so do the
  // files only their page can use (capture.js PAGE_ONLY).
  const filters = [
    ...PAGE_ONLY.map((re) => re.source),
    ...hosts.wild.map((h) => `^[a-z]+://([^/]*\\.)?${esc(h)}(:[0-9]+)?/`),
    ...((rules && rules.excludedAddresses) || []).map(addressRegex).filter(Boolean),
  ];
  const allows = filters.slice(0, OPENED_ALLOWS).map((regexFilter, i) => ({
    id: OPENED_ALLOW + i,
    priority: 2,
    action: { type: "allow" },
    condition: { resourceTypes: PAGE_LOADS, regexFilter },
  }));
  try {
    const old = (await dnr.getSessionRules()).map((r) => r.id);
    await dnr.updateSessionRules({
      // Its own rules only: capture.js's take rule (TAKE_RULE) stays while a take is armed.
      removeRuleIds: old.filter((id) => id === OPENED_RULE || (id >= OPENED_ALLOW && id < OPENED_ALLOW + OPENED_ALLOWS)),
      addRules: openedTypes.length ? [rule, ...allows] : [],
    });
  } catch {
    // Refused: the browser opens them as before.
  }
}

// The names servers gave the files the rules above make downloads of, by address (two minutes):
// "attachment" takes the place of the header that said it ("inline; filename=..."), and the
// browser then names the file after its address. Read from the answer as it came.
const servedNames = new Map();
if (HEADER_RULES && ext.webRequest && ext.webRequest.onHeadersReceived) {
  ext.webRequest.onHeadersReceived.addListener(
    (d) => {
      servedNames.delete(d.url);
      if (!openedTypes.length && !takes.size) return;
      const cd = headerOf(d, "content-disposition");
      const name = /^\s*attachment/i.test(cd) ? "" : savedName(dispositionName(headerText(cd)));
      if (!name) return;
      forget(servedNames, 120000);
      servedNames.set(d.url, { at: Date.now(), name });
    },
    { urls: ["<all_urls>"], types: PAGE_LOADS },
    ["responseHeaders"],
  );
}

// `name` as a file may be called (the browser refuses a name with anything else).
function savedName(name) {
  const last = String(name).split(/[\\/]/).pop() || "";
  return last.replace(/[\x00-\x1f\x7f<>:"|?*]/g, "_").replace(/^[\s.]+|[\s.]+$/g, "").slice(0, 200);
}

// Its server's name for a file those rules made a download, or "" (the browser's own is right).
function servedName(item, url) {
  const s = item.byExtensionId ? null : servedNames.get(url);
  if (!s || Date.now() - s.at > 120000) return "";
  const type = extensionOf(item.filename || "");
  return extensionOf(s.name) || !type ? s.name : `${s.name}.${type}`;
}
