// The hand-off's cookies, and the sites the extension may read. A part of the background:
// background.js loads the parts in order, into one scope.

// ---- the hand-off ------------------------------------------------------------------------

// Cookies from the store the download belongs to, never another: Firefox names it on the
// download (private windows and containers each have their own); Chrome's incognito store is "1".
async function cookiesFor(url, { incognito, storeId }) {
  try {
    const query = storeId ? { url, storeId } : incognito ? { url, storeId: "1" } : { url };
    return (await ext.cookies.getAll(query)) || [];
  } catch {
    return [];
  }
}

function header(list) {
  return list.map((c) => `${c.name}=${c.value}`).join("; ");
}

async function cookieHeader(url, ctx) {
  return header(await cookiesFor(url, ctx));
}

// For yt-dlp, which may ask another host of the site than the page's (a YouTube Music page is
// looked up on www.youtube.com): each cookie with the domain, path and flags the browser keeps,
// so the app files `.youtube.com`'s sign-in for every host of it and a host's own cookie for
// that host alone. The header goes too, for an older app. `more`: other addresses the stream's
// requests go to (its page, its keys' server: a key behind the site's session), whose cookies join
// the jar, each under its own domain (the app sends each only where the browser would).
async function videoCookies(url, ctx, more = []) {
  const list = await cookiesFor(url, ctx);
  const seen = new Set(list.map((c) => [c.name, c.domain, c.path].join("|")));
  const all = [...list];
  for (const u of more.filter((u, i) => u && u !== url && /^https?:/i.test(u) && more.indexOf(u) === i).slice(0, 10)) {
    for (const c of await cookiesFor(u, ctx)) {
      const k = [c.name, c.domain, c.path].join("|");
      if (!seen.has(k)) {
        seen.add(k);
        all.push(c);
      }
    }
  }
  const cookieJar = all.map((c) => ({
    name: c.name,
    value: c.value,
    domain: c.domain,
    hostOnly: Boolean(c.hostOnly),
    path: c.path || "/",
    secure: Boolean(c.secure),
    ...(typeof c.expirationDate === "number" ? { expirationDate: c.expirationDate } : {}),
  }));
  return { cookies: header(list), cookieJar };
}

// A file's: the Cookie header of its first address and, when the browser went on from it to other
// sites (a sign-in, a file server), the jar with each of their cookies, for the app to go the same
// way. `d`: the hand-off (handOff); `sent`: what the first address's own request carried.
const FILE_JAR_MAX = 256 * 1024;
async function fileCookies(d, sent) {
  const way = [...(d.hops || []), d.finalUrl].filter((u) => u && siteOf(u) !== siteOf(d.url));
  const cookie = sent ? sent.cookie : "";
  if (!way.length) return { cookies: cookiesAsSent(cookie, await cookieHeader(d.url, d)) };
  const found = await videoCookies(d.url, d, way);
  let jar = jarWithSent(found.cookieJar, d.url, cookie);
  // The last one's own request too: its partitioned cookies aren't listed.
  const last = sentFor(way[way.length - 1], storeOf(d));
  if (last) jar = jarWithSent(jar, way[way.length - 1], last.cookie);
  // Bounded: the host reads 1 MB a message.
  let size = 0;
  const cookieJar = jar.filter((c) => (size += JSON.stringify(c).length) <= FILE_JAR_MAX);
  return { cookies: cookiesAsSent(cookie, found.cookies), ...(cookieJar.length ? { cookieJar } : {}) };
}

// Has the user left this extension the site? With access limited ("On click", some sites), its
// cookies can't be read, and a download handed over without them would fail.
async function siteAccess(url) {
  try {
    const u = new URL(url);
    // By host name: Firefox's match patterns take no port.
    return await ext.permissions.contains({ origins: [`${u.protocol}//${u.hostname}/*`] });
  } catch {
    return false;
  }
}
