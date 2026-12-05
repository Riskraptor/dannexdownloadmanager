// ---- the open port to the host (port.js) -------------------------------------------------------
// One port for the browser's session: many messages at once, each answer matched by its id
// whatever their order, a time limit for each, the host's pushes (Options changed, DDM's ask for
// cookies, its bye), a port that drops (opened again, later each time), and a host or a browser
// without ports (each message by itself, as before).
import assert from "node:assert/strict";
import { fakeApi, load, settle, ok } from "./harness.mjs";

const RULES = { ok: true, version: "0.2.5", types: "ZIP", capture: true, excludedSites: "", excludedAddresses: [], opened: true };
const plain = (m) => (m.rules ? RULES : { ok: true, echo: m.url || null });

// A host keeping ports, on a fake connectNative: each message answered `answer(m)` (undefined:
// never) after `delay(m)` ms, with its id (`old`: a host from before ports, without it; `missing`:
// no host registered). `ports`: those opened; `posted`: every message, in order; each port can
// be pushed to and dropped as its host would.
// `early`: pushed by each port as it opens, before any answer.
function fakeHost(api, { old = false, answer = plain, delay = () => 0, missing = false, early = [] } = {}) {
  const host = { ports: [], posted: [] };
  api.runtime.connectNative = (name) => {
    const heard = [];
    const gone = [];
    const p = {
      name,
      open: true,
      error: null,
      onMessage: { addListener: (f) => heard.push(f) },
      onDisconnect: { addListener: (f) => gone.push(f) },
      postMessage(m) {
        if (!p.open) throw new Error("Attempting to use a disconnected port object");
        const copy = JSON.parse(JSON.stringify(m));
        host.posted.push(copy);
        const a = answer(copy, host.ports.indexOf(p));
        if (a === undefined) return;
        setTimeout(() => {
          if (!p.open) return;
          const out = old ? a : { ...a, id: copy.id, ...(copy.port ? { port: 1 } : {}) };
          heard.forEach((f) => f(JSON.parse(JSON.stringify(out))));
        }, delay(copy));
      },
      disconnect() {
        p.open = false;
      },
      push(v) {
        heard.forEach((f) => f(v));
      },
      // The host gone (`error`: what the browser says of it).
      drop(error) {
        if (!p.open) return;
        p.open = false;
        p.error = error ? { message: error } : null;
        gone.forEach((f) => f());
      },
    };
    host.ports.push(p);
    if (missing) setTimeout(() => p.drop("Specified native messaging host not found."), 0);
    for (const v of early) setTimeout(() => p.push(v), 0);
    return p;
  };
  return host;
}

// The background's timers twenty times quicker (its second's retry is 50 ms here), on a clock
// the checks can move on (`clock.shift`); the longest ones don't hold the checks up at their end.
const clock = { shift: 0 };
class MovedDate extends Date {
  static now() {
    return Date.now() + clock.shift;
  }
}
const quick = {
  Date: MovedDate,
  setTimeout: (f, ms = 0, ...a) => {
    const t = setTimeout(f, ms >= 1000 ? ms / 20 : ms, ...a);
    if (ms >= 30000) t.unref();
    return t;
  },
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// The messages that went by themselves (sendNativeMessage), rules or not.
const alone = (calls) => calls.filter((c) => c[0] === "native" || c[0] === "rules");

// The port opens as the background starts and asks for the rules (its first message says so, an
// older host answering it as ever); then many messages at once, each answer its own whatever
// their order, without the id; nothing by itself.
{
  const { api, calls } = fakeApi({});
  const host = fakeHost(api, { delay: (m) => (m.url ? 60 - Number(m.url.slice(-1)) * 10 : 0) });
  const g = load(api, false, quick);
  await settle();
  assert.equal(host.ports.length, 1, "one port");
  const first = host.posted[0];
  assert.deepEqual([first.port, first.rules, typeof first.id, first.v], [1, true, "number", "0.2.5"]);
  assert.ok(host.posted.some((m) => m.rules && !m.port), "the rules asked once it opened");
  const urls = [1, 2, 3, 4, 5].map((i) => `https://x.test/f${i}`);
  const replies = await Promise.all(urls.map((url) => g.native({ panel: true, url })));
  assert.deepEqual(
    replies.map((r) => r.echo),
    urls,
  );
  assert.ok(replies.every((r) => r.id === undefined && r.port === undefined), "answers as the host's of before");
  const ids = host.posted.filter((m) => m.panel).map((m) => m.id);
  assert.equal(new Set(ids).size, 5, "an id each");
  assert.ok(host.posted.filter((m) => m.panel).every((m) => m.userAgent === "UA" && m.v === "0.2.5"), "each says its browser");
  assert.deepEqual(alone(calls), [], "nothing by itself");
  assert.equal(host.ports.length, 1, "still one port");
  ok("the open port: one for many messages, each answer matched by its id whatever their order");
}

// A message the host doesn't answer in its time fails as before ("not running"); the port stays,
// and the next message on it is answered.
{
  const { api } = fakeApi({});
  const host = fakeHost(api, { answer: (m) => (m.url === "https://x.test/hold.zip" ? undefined : plain(m)) });
  const g = load(api, false, quick);
  await settle();
  const held = await g.native({ url: "https://x.test/hold.zip" }, 40);
  assert.deepEqual([held.ok, held.why, held.error], [false, "not-running", "no answer"]);
  const next = await g.native({ panel: true, url: "https://x.test/next" });
  assert.equal(next.echo, "https://x.test/next");
  assert.equal(host.ports.length, 1);
  ok("the open port: each message's own time limit; the port stays");
}

// An older host answers the port's first message without its id: the port is closed, and every
// message goes by itself from then on (no port tried again). No connectNative (an older browser)
// or Safari: by itself, as ever. A message too large for the host's reading goes by itself too.
{
  const { api, calls } = fakeApi({});
  const host = fakeHost(api, { old: true });
  const g = load(api, false, quick);
  await settle();
  assert.equal(host.ports[0].open, false, "closed");
  const r = await g.native({ panel: true, url: "https://x.test/a" });
  assert.equal(r.ok, true);
  assert.equal(alone(calls).filter((c) => c[0] === "native").length, 1, "by itself");
  assert.equal(host.ports.length, 1, "no port tried again");

  const safari = fakeApi({ safari: true });
  const asked = fakeHost(safari.api);
  const s = load(safari.api, true, quick);
  await settle();
  await s.native({ panel: true, url: "https://x.test/a" });
  assert.equal(asked.ports.length, 0, "Safari keeps no port");

  const big = fakeApi({});
  const bigHost = fakeHost(big.api);
  const b = load(big.api, false, quick);
  await settle();
  await b.native({ url: "https://x.test/form", post: "x".repeat(1 << 20) });
  // Fewer characters than the limit, more bytes in UTF-8.
  await b.native({ url: "https://x.test/form", post: "é".repeat(600000) });
  await b.native({ url: "https://x.test/form", post: "é".repeat(100000) });
  assert.equal(alone(big.calls).length, 2, "too large for the port: by itself");
  assert.equal(bigHost.posted.filter((m) => m.post).length, 1, "the smaller one on the port");
  ok("an older host, a browser without ports, Safari, a message too large: each message by itself");
}

// A push before the port's first answer (the host holds them; in case one comes) isn't taken for
// an older host's answer: the port opens, and the push is heard then.
{
  const { api, calls } = fakeApi({});
  const host = fakeHost(api, { early: [{ push: "rules" }] });
  const g = load(api, false, quick);
  await settle();
  assert.equal(g.rulesLive(), true, "open");
  assert.ok(host.posted.filter((m) => m.rules && !m.port).length >= 1, "the rules asked");
  await g.native({ panel: true, url: "https://x.test/a" });
  assert.deepEqual(alone(calls), [], "nothing by itself");
  assert.equal(host.ports.length, 1);
  ok("a push before the port's first answer: the port opens all the same");
}

// No host registered: the port can't open, and the message fails as by itself ("not installed").
{
  const { api } = fakeApi({});
  fakeHost(api, { missing: true });
  const g = load(api, false, quick);
  await settle();
  const r = await g.native({ panel: true, url: "https://x.test/a" });
  assert.deepEqual([r.ok, r.why], [false, "not-installed"]);
  ok("no host: the port can't open; said as before");
}

// The port drops by itself (the host failed): what waited fails ("host failed"), and it opens
// again after a second, twice as long when it drops again soon, a second again after it stayed.
{
  const { api } = fakeApi({});
  const host = fakeHost(api, { answer: (m, port) => (m.url && port === 0 ? undefined : plain(m)) });
  const g = load(api, false, quick);
  await settle();
  const waiting = g.native({ url: "https://x.test/a.zip" });
  await settle();
  host.ports[0].drop("Native host has exited.");
  const r = await waiting;
  assert.deepEqual([r.ok, r.why], [false, "host-failed"]);
  await wait(20);
  assert.equal(host.ports.length, 1, "not at once");
  await wait(80);
  assert.equal(host.ports.length, 2, "opened again after a second");
  await settle(); // the rules asked as it opened, answered
  host.ports[1].drop();
  await wait(50);
  assert.equal(host.ports.length, 2, "dropped again soon: later");
  await wait(100);
  assert.equal(host.ports.length, 3, "after two seconds");
  await settle();
  clock.shift += 60000; // it stays open a minute
  host.ports[2].drop();
  await wait(20);
  assert.equal(host.ports.length, 3);
  await wait(80);
  assert.equal(host.ports.length, 4, "a second again");
  clock.shift = 0;
  assert.equal((await g.native({ panel: true, url: "https://x.test/b" })).echo, "https://x.test/b");
  ok("the port dropped by itself: what waited fails, opened again after 1 s, then 2 s, back to 1 s once steady");
}

// The host ends on purpose (`bye`): what it hadn't answered goes again on a new port and is
// answered there. Otherwise (DDM quit: its setup may be replacing the host; nothing asked while
// DDM wasn't running) no port until the next message; meanwhile the rules are asked as without
// one.
{
  const { api } = fakeApi({});
  const host = fakeHost(api, { answer: (m, port) => (m.url && port === 0 ? undefined : plain(m)) });
  const g = load(api, false, quick);
  await settle();
  const waiting = g.native({ url: "https://x.test/a.zip" });
  await settle();
  host.ports[0].push({ push: "bye", why: "app-exit" });
  host.ports[0].drop();
  const r = await waiting;
  assert.equal(r.echo, "https://x.test/a.zip", "answered on the new port");
  assert.equal(host.ports.length, 2);
  await settle(); // the rules asked as it opened, answered
  host.ports[1].push({ push: "bye", why: "app-exit" });
  host.ports[1].drop();
  await wait(250);
  assert.equal(host.ports.length, 2, "DDM quit: not by itself");
  assert.equal(g.rulesLive(), false, "the rules asked as without a port meanwhile");
  await g.native({ panel: true, url: "https://x.test/b" });
  assert.equal(host.ports.length, 3, "the next message opens it");
  await settle();
  host.ports[2].push({ push: "bye", why: "idle" });
  host.ports[2].drop();
  await wait(250);
  assert.equal(host.ports.length, 3, "idle: not by itself");
  await g.native({ panel: true, url: "https://x.test/c" });
  assert.equal(host.ports.length, 4, "the next message opens it");
  ok("bye: what wasn't answered goes again on a new port; otherwise the next message opens one");
}

// A host that ends as its port opens, saying `bye` before any answer (DDM quitting just then, a
// host from before it answered first): not a host that failed. The message goes on a new port,
// and the status says nothing went wrong.
{
  const { api } = fakeApi({});
  const host = fakeHost(api, { answer: (m, port) => (port === 0 || port === 1 ? undefined : plain(m)) });
  const g = load(api, false, quick);
  await settle();
  host.ports[0].push({ push: "bye", why: "app-exit" });
  host.ports[0].drop();
  await settle();
  const waiting = g.native({ panel: true, url: "https://x.test/a" });
  await settle();
  assert.equal(host.ports.length, 2, "the next message opens a port");
  host.ports[1].push({ push: "bye", why: "app-exit" });
  host.ports[1].drop();
  const r = await waiting;
  assert.equal(r.echo, "https://x.test/a", "answered on the port after");
  assert.equal(host.ports.length, 3);
  assert.equal((await g.readStatus()).why, null, "nothing went wrong");
  ok("a bye before the port's first answer: the message goes on a new port, no failure said");
}

// The host's pushes: Options changed (the rules asked at once, the button's answers forgotten);
// while the port is open nothing is asked on a timer, and the button's answers are kept; DDM asks
// for an address's cookies (from the right store; refused where the extension may not read).
{
  const { api, calls } = fakeApi({});
  const host = fakeHost(api);
  const g = load(api, false, quick);
  await settle();
  const rulesAsked = () => host.posted.filter((m) => m.rules && !m.port).length;
  const before = rulesAsked();
  await g.freshRules(0);
  await settle();
  assert.equal(rulesAsked(), before, "never on a timer while the port is open");
  const panels = () => host.posted.filter((m) => m.panel).length;
  await g.panelOn("https://v.test/watch");
  clock.shift += 59000; // just under a minute later: still kept (a whole one, and the ms the test takes, is past it)
  await g.panelOn("https://v.test/watch");
  assert.equal(panels(), 1, "kept");
  host.ports[0].push({ push: "rules" });
  await settle();
  assert.equal(rulesAsked(), before + 1, "asked at once");
  await g.panelOn("https://v.test/watch");
  assert.equal(panels(), 2, "asked again after Options changed");
  clock.shift = 0;

  host.ports[0].push({ push: "ask", ask: 5, cookies: { url: "https://tube.test/v.mp4", private: true } });
  await settle();
  const answer = host.posted.find((m) => m.re === 5);
  assert.equal(answer.cookies, "sid=1");
  assert.deepEqual(answer.cookieJar[0], { name: "sid", value: "1", domain: ".tube.test", hostOnly: false, path: "/", secure: true, expirationDate: 1893456000.5 });
  const read = calls.filter((c) => c[0] === "cookies").at(-1)[1];
  assert.deepEqual(read, { url: "https://tube.test/v.mp4", storeId: "1" }, "a private window's store");
  ok("the host's pushes: Options asked at once, never on a timer; the button's answers kept until then; DDM's ask for cookies answered");
}
{
  const { api } = fakeApi({ access: false });
  const host = fakeHost(api);
  load(api, false, quick);
  await settle();
  host.ports[0].push({ push: "ask", ask: 9, cookies: { url: "https://shy.test/a.zip", private: false } });
  await settle();
  assert.deepEqual(
    host.posted.find((m) => m.re === 9),
    { re: 9, error: "site-access" },
  );
  ok("DDM's ask for cookies: refused where the extension may not read the site");
}

// The port closes (DDM quit, or the host failed): the button's answers kept on it are forgotten,
// since nothing would say Options changed before DDM is back; the next question opens a port.
for (const end of ["bye", "drop"]) {
  const { api } = fakeApi({});
  const host = fakeHost(api);
  const g = load(api, false, quick);
  await settle();
  const panels = () => host.posted.filter((m) => m.panel).length;
  await g.panelOn("https://v.test/watch");
  await g.panelOn("https://v.test/watch");
  assert.equal(panels(), 1, `${end}: kept while the port is open`);
  if (end === "bye") host.ports[0].push({ push: "bye", why: "app-exit" });
  host.ports[0].drop(end === "drop" ? { message: "Native host has exited." } : undefined);
  await settle();
  await g.panelOn("https://v.test/watch");
  assert.equal(panels(), 2, `${end}: asked again`);
  assert.equal(host.ports.length, 2, `${end}: on a new port`);
}
ok("the port closed: the button's answers forgotten, asked again on a new port");

// Firefox keeps the same port from its background page.
{
  const { api } = fakeApi({ firefox: true });
  const host = fakeHost(api);
  const g = load(api, true, quick);
  await settle();
  const r = await g.native({ panel: true, url: "https://x.test/ff" });
  assert.equal(r.echo, "https://x.test/ff");
  assert.equal(host.ports.length, 1);
  ok("Firefox: the same open port");
}
