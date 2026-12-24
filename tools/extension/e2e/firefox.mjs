// Firefox's driver (Firefox, Waterfox) over WebDriver BiDi: the same session as chromium.mjs's.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { FIREFOX_ID, firefoxExtension, FIREFOX_UUID, sleep, until, killTree, killProfile, Bidi } from "./base.mjs";
import { PILL_STYLE, PICKS } from "./chromium.mjs";

export async function firefox(bin, profile, dl, page, ready) {
  const port = 9300 + Math.floor(Math.random() * 500);
  const pref = (k, v) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`;
  fs.writeFileSync(
    path.join(profile, "user.js"),
    [
      pref("browser.download.dir", dl),
      pref("browser.download.folderList", 2),
      pref("browser.download.useDownloadDir", true),
      // E2E_FIREFOX_ASK=1: every case with the browser asking what to do with each new type
      // (Waterfox's default, #208); else it doesn't (Firefox's).
      pref("browser.download.always_ask_before_handling_new_types", process.env.E2E_FIREFOX_ASK === "1"),
      pref("browser.shell.checkDefaultBrowser", false),
      pref("datareporting.policy.dataSubmissionEnabled", false),
      pref("browser.aboutwelcome.enabled", false),
      // An extension's host permissions are granted without asking (MV3 asks the user).
      pref("extensions.originControls.grantByDefault", true),
      // Alt+click saves the link, as in Chromium (Firefox's default ignores an Alt+click on a
      // link: then nothing is downloaded at all, by the browser or DDM).
      pref("browser.altClickSave", true),
      // The extension's address, known in advance (its pages opened in a tab).
      pref("extensions.webextensions.uuids", JSON.stringify({ [FIREFOX_ID]: FIREFOX_UUID })),
    ].join("\n"),
  );
  const proc = spawn(bin, ["-headless", "-no-remote", "-profile", profile, "--remote-debugging-port", String(port), "--width=1280", "--height=900"], {
    // Headless even where its launcher restarts it without the flag. System access (this test
    // profile only, its protocol on 127.0.0.1): to open the extension's own pages in a tab.
    env: { ...process.env, MOZ_HEADLESS: "1", MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: "1" },
    stdio: "ignore",
    windowsHide: true,
  });
  try {
    const ws = await until("Firefox's remote protocol", 30000, () =>
      new Promise((resolve) => {
        const s = new WebSocket(`ws://127.0.0.1:${port}/session`);
        s.addEventListener("open", () => resolve(s));
        s.addEventListener("error", () => resolve(null));
      }),
    );
    const bidi = new Bidi(ws);
    // The remote case's server certificate, as in Chromium (above).
    const { capabilities } = await bidi.send("session.new", { capabilities: { alwaysMatch: { acceptInsecureCerts: true } } });
    const major = Number(String(capabilities.browserVersion || "").split(".")[0]) || 0;
    // A temporary add-on (unsigned is fine), gone with the profile.
    const { extension } = await bidi.send("webExtension.install", { extensionData: firefoxExtension });
    await ready();
    const { contexts } = await bidi.send("browsingContext.getTree", {});
    const context = contexts[0].context;
    // BiDi returns objects in its own form: the value goes through JSON instead.
    const evaluate = async (expression) => {
      const json = `(async () => JSON.stringify(await (${expression})))()`;
      const r = await bidi.send("script.evaluate", { expression: json, target: { context }, awaitPromise: true, userActivation: true });
      if (r.type === "exception") throw new Error(`evaluate: ${r.exceptionDetails.text} ${expression}`);
      return r.result.value === undefined ? undefined : JSON.parse(r.result.value);
    };
    // `source` run in every new document of the tab before its own scripts (the page's world);
    // a function that stops it.
    const onNewDocument = async (source) => {
      const { script } = await bidi.send("script.addPreloadScript", { functionDeclaration: `() => { ${source}; }`, contexts: [context] });
      return () => bidi.send("script.removePreloadScript", { script }).catch(() => {});
    };
    const navigate = async (url, { download = false } = {}) => {
      if (!download) return bidi.send("browsingContext.navigate", { context, url, wait: "complete" });
      // The navigation ends in a download (an error for BiDi): the page stays.
      await bidi.send("browsingContext.navigate", { context, url, wait: "none" }).catch(() => {});
      await sleep(500);
      await until("the page", 15000, () => evaluate("document.readyState === 'complete'").catch(() => false));
    };
    await navigate(page);
    // The frame of another site under the page's point (x, y), and the point in it: Firefox's
    // WebDriver BiDi doesn't carry the page's pointer into a frame that another process runs (the
    // system's mouse is carried there), so the frame's own context takes it. null over the page.
    const frameAt = async (x, y) => {
      const r = await bidi
        .send("script.evaluate", {
          expression: `[...document.querySelectorAll("iframe")].filter((f) => { try { return !f.contentDocument; } catch { return true; } }).map((f) => { const b = f.getBoundingClientRect(); return [f.contentWindow, b.left + f.clientLeft, b.top + f.clientTop, f.clientWidth, f.clientHeight]; })`,
          target: { context },
          awaitPromise: false,
        })
        .catch(() => null);
      for (const f of (r && r.result && r.result.value) || []) {
        const [win, l, t, w, h] = (f.value || []).map((v) => (v.type === "window" ? v.value.context : v.value));
        if (win && x >= l && x < l + w && y >= t && y < t + h) return { at: win, x: x - l, y: y - t };
      }
      return null;
    };
    // Alt, Ctrl or Shift held: a key source pressing them before the pointer's actions, tick for
    // tick, and letting them go after.
    const mouse = async (x, y, act = "move", { alt = false, ctrl = false, shift = false } = {}) => {
      const into = await frameAt(x, y);
      if (into) ({ x, y } = into);
      const actions = [{ type: "pointerMove", x: Math.round(x), y: Math.round(y) }];
      if (act === "click" || act === "down") actions.push({ type: "pointerDown", button: 0 });
      if (act === "click" || act === "up") actions.push({ type: "pointerUp", button: 0 });
      const sources = [{ type: "pointer", id: "mouse", actions }];
      // WebDriver's Ctrl, Alt and Shift.
      const keys = [ctrl && "\uE009", alt && "\uE00A", shift && "\uE008"].filter(Boolean);
      if (keys.length) {
        const pause = () => ({ type: "pause" });
        // The keys go down a tick each while the pointer waits (the first with its move), the
        // pointer clicks while they are held, then they come up.
        const moves = actions.length;
        for (let i = 1; i < keys.length; i++) actions.unshift(pause());
        sources.push({
          type: "key",
          id: "keyboard",
          actions: [
            ...keys.map((value) => ({ type: "keyDown", value })),
            ...Array.from({ length: moves - 1 }, pause),
            ...keys.map((value) => ({ type: "keyUp", value })),
          ],
        });
        for (let i = 0; i < keys.length; i++) actions.push(pause());
      }
      await bidi.send("input.performActions", { context: into ? into.at : context, actions: sources });
    };
    // WebDriver key codes.
    const KEYS = { ArrowDown: "\uE015", ArrowUp: "\uE013", Enter: "\uE007", Tab: "\uE004" };
    const key = (k) =>
      bidi.send("input.performActions", {
        context,
        actions: [{ type: "key", id: "keyboard", actions: [{ type: "keyDown", value: KEYS[k] }, { type: "keyUp", value: KEYS[k] }] }],
      });
    // A function (PILL_STYLE, PICKS) run on the button's closed shadow root, which BiDi
    // serializes with includeShadowTree "all": its JSON answer, parsed; null without the button.
    // The page's own document first, then its frames' (a player in an inline frame).
    const inShadowOf = async (fn, ctx) => {
      const r = await bidi.send("script.evaluate", {
        expression: `document.querySelector("ddm-video-button")`,
        target: { context: ctx },
        awaitPromise: false,
        resultOwnership: "root",
        serializationOptions: { includeShadowTree: "all", maxDomDepth: 1 },
      });
      const shadow = r.result && r.result.value && r.result.value.shadowRoot;
      if (!shadow || !shadow.sharedId) return null;
      const c = await bidi.send("script.callFunction", {
        functionDeclaration: fn,
        this: { sharedId: shadow.sharedId },
        target: { context: ctx },
        awaitPromise: false,
      });
      return c.result && c.result.value ? JSON.parse(c.result.value) : null;
    };
    const inShadow = async (fn) => {
      const own = await inShadowOf(fn, context);
      if (own) return own;
      const { contexts: tree } = await bidi.send("browsingContext.getTree", { root: context }).catch(() => ({ contexts: [] }));
      const frames = [];
      const walk = (n) => (n.children || []).forEach((c) => (frames.push(c.context), walk(c)));
      (tree || []).forEach(walk);
      for (const f of frames) {
        const got = await inShadowOf(fn, f).catch(() => null);
        if (got) return got;
      }
      return null;
    };
    const pill = (fn = PILL_STYLE) => inShadow(fn);
    const picks = (reveal) => inShadow(PICKS(reveal));
    // Another tab at `url` (the extension's own pages too): its `evaluate` and `close`.
    // A web page can't be sent to an extension's page: the browser's own window (its chrome
    // scope, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS) opens that tab instead.
    const tab = async (url) => {
      let c;
      if (url.startsWith("moz-extension:")) {
        const { contexts: windows } = await bidi.send("browsingContext.getTree", { "moz:scope": "chrome" });
        const open = `gBrowser.addTab(${JSON.stringify(url)}, { triggeringPrincipal: Services.scriptSecurityManager.getSystemPrincipal() }) && "opened"`;
        await bidi.send("script.evaluate", { expression: open, target: { context: windows[0].context }, awaitPromise: false, "moz:scope": "chrome" });
        c = await until("the extension's page in a tab", 10000, async () => {
          const { contexts: tabs } = await bidi.send("browsingContext.getTree", {});
          return (tabs.find((x) => x.url === url) || {}).context;
        });
      } else {
        c = (await bidi.send("browsingContext.create", { type: "tab", background: true })).context;
        await bidi.send("browsingContext.navigate", { context: c, url, wait: "complete" });
      }
      const ev = async (expression) => {
        const json = `(async () => JSON.stringify(await (${expression})))()`;
        const r = await bidi.send("script.evaluate", { expression: json, target: { context: c }, awaitPromise: true, userActivation: true });
        if (r.type === "exception") throw new Error(`evaluate: ${r.exceptionDetails.text} ${expression}`);
        return r.result.value === undefined ? undefined : JSON.parse(r.result.value);
      };
      // A click at the centre of `selector`, as a user's (the tab brought to the front first):
      // what a browser lets an extension's page ask a permission from.
      const click = async (selector) => {
        // An extension's page is privileged: BiDi won't bring it to the front, the browser's
        // window does.
        await inBrowser(`(() => { const t = [...gBrowser.tabs].find((x) => x.linkedBrowser.currentURI.spec === ${JSON.stringify(url)}); if (t) gBrowser.selectedTab = t; return Boolean(t); })()`);
        const r = await ev(`(() => { const b = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; })()`);
        await bidi.send("input.performActions", {
          context: c,
          actions: [{ type: "pointer", id: "mouse", actions: [{ type: "pointerMove", x: Math.round(r[0]), y: Math.round(r[1]) }, { type: "pointerDown", button: 0 }, { type: "pointerUp", button: 0 }] }],
        });
      };
      return { evaluate: ev, click, close: () => bidi.send("browsingContext.close", { context: c }).catch(() => {}) };
    };
    // An expression in the browser's own window (its chrome scope): its preferences, its console,
    // its permission prompts.
    const inBrowser = async (expression) => {
      const { contexts: windows } = await bidi.send("browsingContext.getTree", { "moz:scope": "chrome" });
      const json = `(async () => JSON.stringify(await (${expression})))()`;
      const r = await bidi.send("script.evaluate", { expression: json, target: { context: windows[0].context }, awaitPromise: true, "moz:scope": "chrome" });
      if (r.type === "exception") throw new Error(`in the browser: ${r.exceptionDetails.text} ${expression}`);
      return r.result.value === undefined ? undefined : JSON.parse(r.result.value);
    };
    // The page's right-click menu at (x, y), and its item `label` chosen (#155): a right-click,
    // then the item activated in the browser's own window (its chrome scope). "chosen", or the
    // items there were.
    const menu = async (x, y, label) => {
      await bidi.send("input.performActions", {
        context,
        actions: [{ type: "pointer", id: "mouse", actions: [{ type: "pointerMove", x: Math.round(x), y: Math.round(y) }, { type: "pointerDown", button: 2 }, { type: "pointerUp", button: 2 }] }],
      });
      const { contexts: windows } = await bidi.send("browsingContext.getTree", { "moz:scope": "chrome" });
      const pick = `(async () => {
        const menu = document.getElementById("contentAreaContextMenu");
        const shown = () => [...menu.querySelectorAll("menuitem")].filter((m) => !m.hidden);
        for (let i = 0; i < 50 && !shown().some((m) => m.label === ${JSON.stringify(label)}); i++) await new Promise((r) => setTimeout(r, 100));
        const item = shown().find((m) => m.label === ${JSON.stringify(label)});
        if (!item) { const all = shown().map((m) => m.label).join(" | "); menu.hidePopup(); return "not there: " + all; }
        const at = gContextMenu ? { onVideo: gContextMenu.onVideo, mediaURL: gContextMenu.mediaURL, linkURL: gContextMenu.linkURL } : null;
        // Several items of one extension are in a menu of its own, which a person opens first.
        const own = item.closest("menupopup");
        if (own !== menu) {
          own.parentNode.openMenu(true);
          for (let i = 0; i < 50 && own.state !== "open"; i++) await new Promise((r) => setTimeout(r, 100));
        }
        own.activateItem(item);
        return "chosen " + JSON.stringify(at);
      })()`;
      const r = await bidi.send("script.evaluate", { expression: pick, target: { context: windows[0].context }, awaitPromise: true, "moz:scope": "chrome" });
      if (r.type === "exception") throw new Error(`the menu: ${r.exceptionDetails.text}`);
      return r.result.value;
    };
    // The tab's requests to `hosts` answered here (as in Chromium, above).
    let respond = null;
    const serve = async (hosts, answer) => {
      const listens = Boolean(respond);
      respond = answer;
      // One listener for the tab: two would answer the same request twice.
      if (!listens) bidi.on((m) => {
        if (m.method !== "network.beforeRequestSent" || !m.params.isBlocked) return;
        const request = m.params.request.request;
        const r = respond(m.params.request.url);
        if (!r) return bidi.send("network.continueRequest", { request }).catch(() => {});
        bidi
          .send("network.provideResponse", {
            request,
            statusCode: r.status,
            reasonPhrase: r.status === 200 ? "OK" : "Not Found",
            headers: [{ name: "Content-Type", value: { type: "string", value: r.type } }],
            // Bytes (a sound) as such: refused as a string, they left the page waiting for ever.
            body: Buffer.isBuffer(r.body) ? { type: "base64", value: r.body.toString("base64") } : { type: "string", value: r.body },
          })
          .catch(() => bidi.send("network.failRequest", { request }).catch(() => {}));
      });
      await bidi.send("session.subscribe", { events: ["network.beforeRequestSent"], contexts: [context] });
      const urlPatterns = hosts.flatMap((hostname) => ["http", "https"].map((protocol) => ({ type: "pattern", protocol, hostname })));
      await bidi.send("network.addIntercept", { phases: ["beforeRequestSent"], urlPatterns, contexts: [context] });
    };
    return {
      extension,
      serve,
      // Another add-on (the folder `dir`), temporary beside ours: its ID; and removed again.
      install: async (dir) => (await bidi.send("webExtension.install", { extensionData: { type: "path", path: dir } })).extension,
      uninstall: (id) => bidi.send("webExtension.uninstall", { extension: id }),
      inBrowser,
      base: `moz-extension://${FIREFOX_UUID}/`,
      major,
      evaluate,
      onNewDocument,
      mouse,
      menu,
      navigate,
      key,
      pill,
      picks,
      tab,
      close: () => {
        ws.close();
        killTree(proc);
        killProfile(profile);
      },
    };
  } catch (e) {
    killTree(proc);
    killProfile(profile);
    throw e;
  }
}
