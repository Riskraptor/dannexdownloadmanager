// A page's many links on their way to DDM (Download all links, a selection's, its pictures, its
// videos and sounds). A part of the background: background.js loads the parts in order, into one
// scope.

// ---- more links than one message holds -----------------------------------------------------

// What one message carries, in bytes: the host reads 1 MB at most (PORT_MAX), the browser's name,
// the page and its cookies with it.
const LINKS_PART = 700 << 10;
const bytesOf = (v) => new TextEncoder().encode(JSON.stringify(v)).length + 1;

// `message` ({links, texts, ...}) as messages of LINKS_PART at most, each with a run of the links
// and their texts. DDM adds each part's to the Link grabber already open, so the parts come
// together in one list, which says how many it has. An address too long for DDM stays out.
function linkParts(message) {
  const { links, texts, ...rest } = message;
  const room = Math.max(LINKS_PART - bytesOf(rest), LINKS_PART >> 2);
  const parts = [];
  let size = Infinity;
  links.forEach((url, i) => {
    if (typeof url !== "string" || url.length > URL_MAX) return;
    const text = texts ? String(texts[i] || "") : "";
    const more = bytesOf(url) + (texts ? bytesOf(text) : 0);
    if (size + more > room) {
      parts.push({ ...rest, links: [], ...(texts ? { texts: [] } : {}) });
      size = 0;
    }
    const part = parts[parts.length - 1];
    part.links.push(url);
    if (texts) part.texts.push(text);
    size += more;
  });
  return parts;
}

// The parts sent one after the other, so the list keeps the page's order: the last answer, or
// the first that isn't a yes.
async function sendLinks(parts) {
  let reply = { ok: false, why: "refused" };
  for (const part of parts) {
    reply = await native(part);
    if (!reply.ok) break;
  }
  return reply;
}

// ---- links for another DDM (#157) ------------------------------------------------------------

// Another DDM is on another computer, often a server with no window at all: its Link grabber
// would open where nobody sees it. The person ticks the links here, on a page of the extension's
// (links.html), and the ones ticked are added there. The page takes its list as it opens.
const PICKS_KEPT = 5;
const picks = new Map();
async function pickLinks(message) {
  // A private window's links are listed only in a private window. Chromium shows no page of an
  // extension's there (they open in a normal window): none listed, and the button says why.
  if (message.private && !FIREFOX) {
    toolbarSaid("–", BADGE_GREY, "toolbar_private_links");
    return { ok: false, why: "said" };
  }
  const r = await storedRules();
  const listed = typePatterns((r && r.types) || DEFAULT_TYPES);
  const texts = message.texts || [];
  const links = message.links
    .map((url, i) => ({ url, text: String(texts[i] || "") }))
    .filter((l) => typeof l.url === "string" && l.url.length <= URL_MAX)
    // Ticked as it opens: the files DDM takes by itself.
    .map((l) => ({ ...l, on: listed.some((p) => p.test(extensionOf(pathOf(l.url)))) }));
  if (!links.length) return { ok: false, why: "refused" };
  const id = crypto.randomUUID();
  picks.set(id, { links, private: Boolean(message.private) });
  for (const old of picks.keys()) {
    if (picks.size <= PICKS_KEPT) break;
    picks.delete(old);
  }
  try {
    await ext.tabs.create({ url: ext.runtime.getURL(`links.html#${id}`) });
  } catch {
    return { ok: false, why: "refused" };
  }
  return { ok: true };
}

// What links.html asks: its list (`links-list`), a link added there (`links-add`: waiting in the
// main queue, so a hundred don't start at once), and that queue started (`links-start`).
async function picksMessage(m) {
  const target = await remoteTarget();
  if (m.type === "links-list") {
    const pick = picks.get(m.id);
    return pick ? { ok: true, ...pick, to: target ? new URL(target.url).host : "" } : { ok: false };
  }
  if (!target) return { ok: false };
  if (m.type === "links-add") {
    if (typeof m.url !== "string" || m.url.length > URL_MAX) return { ok: false };
    return remoteSend(target, { url: m.url, private: Boolean(m.private), later: true });
  }
  const list = await remoteCall(target.url, "api/list", null, target.token);
  const main = list.status === 200 && list.body && Array.isArray(list.body.queues) ? list.body.queues[0] : null;
  if (!main || typeof main.name !== "string") return { ok: false };
  if (main.running) return { ok: true };
  return { ok: (await remoteCall(target.url, "api/queue", { name: main.name, start: true }, target.token)).status === 200 };
}
