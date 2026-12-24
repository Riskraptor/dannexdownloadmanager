// The links of all the browser's open tabs (background/open-tabs.js), in real tabs: read, one put
// to sleep woken and put back, only the sites Options names. That a tab's link reached DDM shows
// in the lab's log: Link grabber asks the server about it.
import { LAB, sleep, until } from "../base.mjs";
import { requests, brief, stopApp } from "../app.mjs";
import { optionsReach } from "../options.mjs";

const LABEL = "Download links from all open tabs with DDM";
const page = (p) => `${LAB}/page?link=${encodeURIComponent(p)}`;

// The command, as chosen in the page's right-click menu: Firefox's own menu; Chromium's can't be
// reached by a test, so what its click runs is called.
async function choose(s) {
  if (!s.menu) return void (await s.inExtension("gatherTabs(false)"));
  // The page's empty part, under its link.
  const said = await s.menu(640, 600, LABEL);
  if (!said.startsWith("chosen")) throw new Error(`the page's menu: ${said}`);
}

// The tab at `url` put to sleep; and whether it sleeps.
async function sleeping(s, url, put = false) {
  if (s.inBrowser) {
    const tab = `[...gBrowser.tabs].find((x) => x.linkedBrowser.currentURI.spec === ${JSON.stringify(url)})`;
    if (put) await s.inBrowser(`(gBrowser.discardBrowser(${tab}, true), true)`);
    return s.inBrowser(`Boolean(${tab} && !${tab}.linkedPanel)`);
  }
  const tab = `(await chrome.tabs.query({})).find((x) => x.url === ${JSON.stringify(url)})`;
  if (put) await s.inExtension(`(async () => void (await chrome.tabs.discard((${tab}).id)))()`);
  return s.inExtension(`(async () => Boolean((${tab} || {}).discarded))()`);
}

// Firefox's tabs open, and those in its list of tabs closed lately.
const tally = async (s) => (s.inBrowser ? String(await s.inBrowser("[gBrowser.tabs.length, SessionStore.getClosedTabCount(window)]")) : "");

export const TAB_CASES = {
  async tabs(t) {
    const s = t.session;
    const link = (n) => `/gen/64K/e2e-tab-${n}-${t.name}.zip`;
    const open = [];
    const done = [];
    const asked = async (n) => (await requests(link(n))).length > 0;
    try {
      await s.navigate(page(link("here")));
      for (const n of ["second", "asleep"]) open.push(await s.tab(page(link(n))));
      await until("the tabs loaded", 10000, async () => {
        for (const o of open) if (!(await o.evaluate("document.readyState === 'complete' && Boolean(document.getElementById('link'))"))) return false;
        return true;
      });
      await optionsReach(t, null, (st) => st.rules.tabSites === "");
      if (!(await sleeping(s, page(link("asleep")), true))) throw new Error("the browser didn't put the tab to sleep");
      const before = await tally(s);
      await choose(s);
      for (const n of ["here", "second", "asleep"]) {
        await until(`DDM asking about the link of the tab "${n}"`, 30000, () => asked(n)).catch(async (e) => {
          const seen = await Promise.all(["here", "second", "asleep"].map(async (k) => `${k}: ${(await requests(link(k))).map(brief).join(", ") || "nothing"}`));
          throw new Error(`${e.message} (${seen.join("; ")})`);
        });
      }
      done.push("three tabs' links in Link grabber, one of a sleeping tab");
      await until("the tab asleep again", 10000, () => sleeping(s, page(link("asleep"))));
      done.push("which sleeps again");
      await until("no tab left over, open or closed lately", 10000, async () => (await tally(s)) === before).catch(async (e) => {
        throw new Error(`${e.message}: ${before}, then ${await tally(s)}, ${await s.inBrowser("SessionStore.getClosedTabDataForWindow(window).map((t) => JSON.stringify([t.state.entries.map((e) => e.url), t.state.index]))")}`);
      });
      // Other sites chosen in Options: no tab of the lab's is read.
      await s.navigate(page(link("left")));
      await optionsReach(t, { tab_sites: "files.example" }, (st) => st.rules.tabSites === "files.example");
      await choose(s);
      await sleep(4000);
      if (await asked("left")) throw new Error("another site chosen in Options: the tab was read all the same");
      done.push("another site chosen in Options: none read");
    } finally {
      await optionsReach(t, { tab_sites: "" }, (st) => st.rules.tabSites === "").catch(() => {});
      for (const o of open) await o.close();
      // Link grabber's window goes with it.
      await stopApp();
    }
    return done.join("; ");
  },
};
