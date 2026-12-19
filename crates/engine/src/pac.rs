//! Proxy auto-config (Options → Proxy / Socks → "Use automatic configuration script"): the
//! script's `FindProxyForURL(url, host)` decides the proxy for each address. It runs in a small
//! JavaScript engine (QuickJS), with the helper functions PAC scripts expect written here (our
//! own, from the PAC definition) and DNS answered by the system. The script comes from the
//! network: it gets the language only (no files, no modules), limited memory and a limited time,
//! and of a secure address only the server, as in browsers (`shown`).

use std::cell::Cell;
use std::collections::HashMap;
use std::net::{IpAddr, ToSocketAddrs};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rquickjs::prelude::{Coerced, Opt};
use rquickjs::{CatchResultExt, Context, Function, Runtime, Value};
use url::Url;

/// Where a request goes, in the script's order of preference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Direct,
    /// A proxy address: `http://host:port`, `https://…` or `socks5://…`.
    Proxy(String),
}

/// The routes for `url` under `script`: its answer's entries that DDM can use, in order (the
/// first is taken). Err if the script doesn't run.
pub fn routes(script: &Arc<str>, url: &Url) -> Result<Vec<Route>, String> {
    use std::hash::{Hash, Hasher};
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let shown = shown(url);
    // Kept per script (its text's hash) and what it was given.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    script.hash(&mut h);
    let key = (h.finish(), shown.clone());
    if let Some((r, at)) = CACHE.lock().unwrap().as_ref().and_then(|c| c.get(&key))
        && at.elapsed() < KEPT_FOR
    {
        return Ok(r.clone());
    }
    let answer = run(script, &shown, &host)?;
    let r = parse(&answer);
    let mut cache = CACHE.lock().unwrap();
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() >= KEPT_MOST {
        cache.clear();
    }
    cache.insert(key, (r.clone(), Instant::now()));
    Ok(r)
}

/// `url` as the script is given it: never its login or fragment, and of a secure address only
/// the server (`https://host:port/`). The rest is nobody's on the way, the script's neither.
fn shown(url: &Url) -> String {
    let mut shown = url.clone();
    let _ = shown.set_username("");
    let _ = shown.set_password(None);
    shown.set_fragment(None);
    if url.scheme() != "http" {
        shown.set_path("/");
        shown.set_query(None);
    }
    shown.into()
}

type Answers = HashMap<(u64, String), (Vec<Route>, Instant)>;
static CACHE: Mutex<Option<Answers>> = Mutex::new(None);
/// An answer may go by the time of day or by this computer's address: asked again after this.
const KEPT_FOR: Duration = Duration::from_secs(60);
const KEPT_MOST: usize = 1000;

/// `FindProxyForURL`'s answer: `PROXY a:8080; SOCKS b:1080; DIRECT` → routes, unknown kinds
/// skipped. An empty answer means direct.
pub fn parse(answer: &str) -> Vec<Route> {
    let mut out: Vec<Route> = answer
        .split(';')
        .filter_map(|entry| {
            let mut it = entry.split_whitespace();
            let kind = it.next()?.to_ascii_uppercase();
            let at = it.next();
            match (kind.as_str(), at) {
                ("DIRECT", _) => Some(Route::Direct),
                ("PROXY" | "HTTP", Some(a)) => Some(Route::Proxy(format!("http://{a}"))),
                ("HTTPS", Some(a)) => Some(Route::Proxy(format!("https://{a}"))),
                ("SOCKS" | "SOCKS5", Some(a)) => Some(Route::Proxy(format!("socks5://{a}"))),
                ("SOCKS4", Some(a)) => Some(Route::Proxy(format!("socks4://{a}"))),
                _ => None,
            }
        })
        .collect();
    if out.is_empty() {
        out.push(Route::Direct);
    }
    out
}

/// What a script may take: memory (a PAC script needs well under 1 MB), stack (deep recursion
/// stops there, short of the thread's own) and running time (the system's DNS answers not
/// counted, up to `DNS_LIMIT` of them: a script that keeps looking up slow names still ends).
/// Past one it stops with an error.
const MEMORY_LIMIT: usize = 32 << 20;
const STACK_LIMIT: usize = 512 << 10;
const TIME_LIMIT: Duration = Duration::from_secs(2);
const DNS_LIMIT: Duration = Duration::from_secs(30);
/// QuickJS asks whether to stop about once per 10,000 steps (jumps and calls): 100 asks is a
/// million steps, far more than the largest real PAC script takes, and a fraction of a second
/// for an endless loop.
const RUNAWAY_WORK: u32 = 100;

/// Run the script and call `FindProxyForURL(url, host)`.
fn run(script: &str, url: &str, host: &str) -> Result<String, String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_max_stack_size(STACK_LIMIT);
    // QuickJS asks now and then while the script runs; a DNS lookup moves the end on by the
    // time it took, never past `last`.
    let begun = Instant::now();
    let last = begun + TIME_LIMIT + DNS_LIMIT;
    let end = Rc::new(Cell::new(begun + TIME_LIMIT));
    let over = end.clone();
    // Stopped once past its time having also done a runaway's work: on a busy computer a
    // script that barely got the processor isn't cut off for the time it spent waiting (it
    // would then go unused and the system's proxy taken instead).
    let mut work = 0u32;
    rt.set_interrupt_handler(Some(Box::new(move || {
        work = work.saturating_add(1);
        runaway(work, Instant::now(), over.get())
    })));
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    ctx.with(|ctx| {
        let find = (|| {
            let global = ctx.globals();
            let lookup = move |host: Opt<Coerced<String>>| {
                let start = Instant::now();
                let ip = resolve(&host.0.map(|h| h.0).unwrap_or_default());
                end.set((end.get() + start.elapsed()).min(last));
                ip
            };
            global.set("__mdmResolve", Function::new(ctx.clone(), lookup)?)?;
            global.set("__mdmMyIp", Function::new(ctx.clone(), my_ip)?)?;
            ctx.eval::<(), _>(HELPERS)?;
            ctx.eval::<(), _>(script)?;
            global.get::<_, Value>("FindProxyForURL")
        })()
        .catch(&ctx)
        .map_err(|e| e.to_string())?;
        let find = find
            .into_function()
            .ok_or_else(|| "the script has no FindProxyForURL".to_owned())?;
        find.call::<_, Coerced<String>>((url, host))
            .catch(&ctx)
            .map(|answer| answer.0)
            .map_err(|e| e.to_string())
    })
}

/// Whether a script asked `work` times by now is to be stopped: past its `end`, and busy.
fn runaway(work: u32, now: Instant, end: Instant) -> bool {
    work >= RUNAWAY_WORK && now > end
}

/// `__mdmResolve(host)`: the host's first IPv4 address, or "".
fn resolve(host: &str) -> String {
    (host, 0)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.find(|s| s.is_ipv4()))
        .map(|s| s.ip().to_string())
        .unwrap_or_default()
}

/// `__mdmMyIp()`: this computer's address on its network (the one a connection out would use;
/// nothing is sent), else 127.0.0.1.
fn my_ip() -> String {
    crate::net::source_address(IpAddr::from([192, 0, 2, 1]))
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
        .to_string()
}

/// The functions PAC scripts may call (as browsers provide them).
const HELPERS: &str = r#"
function isPlainHostName(host) { return String(host).indexOf('.') < 0; }
function dnsDomainIs(host, domain) {
  host = String(host).toLowerCase(); domain = String(domain).toLowerCase();
  return host.length >= domain.length && host.substring(host.length - domain.length) === domain;
}
function localHostOrDomainIs(host, hostdom) {
  host = String(host).toLowerCase(); hostdom = String(hostdom).toLowerCase();
  return host === hostdom || (host.indexOf('.') < 0 && hostdom.indexOf(host + '.') === 0);
}
function dnsResolve(host) { var a = __mdmResolve(String(host)); return a === '' ? null : a; }
function isResolvable(host) { return dnsResolve(host) !== null; }
function myIpAddress() { return __mdmMyIp(); }
function dnsDomainLevels(host) { return String(host).split('.').length - 1; }
function __mdmAddr(s) {
  var p = String(s).split('.');
  if (p.length !== 4) return null;
  var n = 0;
  for (var i = 0; i < 4; i++) {
    if (!/^\d+$/.test(p[i])) return null;
    var x = parseInt(p[i], 10);
    if (x > 255) return null;
    n = n * 256 + x;
  }
  return n;
}
function convert_addr(ipchars) { var n = __mdmAddr(ipchars); return n === null ? 0 : n; }
function isInNet(host, pattern, mask) {
  var ip = __mdmAddr(host) !== null ? host : dnsResolve(host);
  if (ip === null) return false;
  var a = __mdmAddr(ip), p = __mdmAddr(pattern), m = __mdmAddr(mask);
  if (a === null || p === null || m === null) return false;
  return ((a & m) >>> 0) === ((p & m) >>> 0);
}
function shExpMatch(str, exp) {
  var re = String(exp).replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.');
  return new RegExp('^' + re + '$').test(String(str));
}
var __mdmDays = ['SUN', 'MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT'];
var __mdmMonths = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
function __mdmGmt(args) { return args.length > 0 && String(args[args.length - 1]).toUpperCase() === 'GMT'; }
function __mdmIn(v, lo, hi) { return lo <= hi ? (v >= lo && v <= hi) : (v >= lo || v <= hi); }
function weekdayRange() {
  var a = Array.prototype.slice.call(arguments), gmt = __mdmGmt(a);
  if (gmt) a.pop();
  var now = new Date(), d = gmt ? now.getUTCDay() : now.getDay();
  var d1 = __mdmDays.indexOf(String(a[0]).toUpperCase());
  var d2 = a.length > 1 ? __mdmDays.indexOf(String(a[1]).toUpperCase()) : d1;
  if (d1 < 0 || d2 < 0) return false;
  return __mdmIn(d, d1, d2);
}
function timeRange() {
  var a = Array.prototype.slice.call(arguments), gmt = __mdmGmt(a);
  if (gmt) a.pop();
  a = a.map(function (x) { return parseInt(x, 10); });
  var now = new Date();
  var h = gmt ? now.getUTCHours() : now.getHours();
  var m = gmt ? now.getUTCMinutes() : now.getMinutes();
  var s = gmt ? now.getUTCSeconds() : now.getSeconds();
  var t = h * 3600 + m * 60 + s;
  if (a.length === 1) return h === a[0];
  if (a.length === 2) return __mdmIn(h, a[0], a[1]);
  if (a.length === 4) return __mdmIn(t, a[0] * 3600 + a[1] * 60, a[2] * 3600 + a[3] * 60 + 59);
  if (a.length === 6) return __mdmIn(t, a[0] * 3600 + a[1] * 60 + a[2], a[3] * 3600 + a[4] * 60 + a[5]);
  return false;
}
function dateRange() {
  var a = Array.prototype.slice.call(arguments), gmt = __mdmGmt(a);
  if (gmt) a.pop();
  var now = new Date();
  var cur = { d: gmt ? now.getUTCDate() : now.getDate(), m: gmt ? now.getUTCMonth() : now.getMonth(),
              y: gmt ? now.getUTCFullYear() : now.getFullYear() };
  // Each argument: a month name, a year (over 31) or a day.
  var parts = a.map(function (x) {
    var i = __mdmMonths.indexOf(String(x).toUpperCase());
    if (i >= 0) return { k: 'm', v: i };
    var n = parseInt(x, 10);
    return n > 31 ? { k: 'y', v: n } : { k: 'd', v: n };
  });
  // Each kind once: that date (24, 'DEC'). Each kind twice: from the first to the second.
  var given = { y: [], m: [], d: [] };
  parts.forEach(function (p) { given[p.k].push(p.v); });
  var kinds = ['y', 'm', 'd'].filter(function (k) { return given[k].length > 0; });
  var times = kinds.length > 0 ? given[kinds[0]].length : 0;
  if (times < 1 || times > 2 || kinds.some(function (k) { return given[k].length !== times; })) return false;
  var key = function (of) { return kinds.reduce(function (sum, k) { return sum * 100 + of(k); }, 0); };
  return __mdmIn(key(function (k) { return cur[k]; }), key(function (k) { return given[k][0]; }),
                 key(function (k) { return given[k][times - 1]; }));
}
function alert() {}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn route(script: &str, url: &str) -> Vec<Route> {
        routes(&Arc::from(script), &Url::parse(url).unwrap()).unwrap()
    }

    #[test]
    fn answers_become_routes() {
        assert_eq!(
            parse("PROXY proxy.corp:8080; SOCKS s.corp:1080; DIRECT"),
            vec![
                Route::Proxy("http://proxy.corp:8080".into()),
                Route::Proxy("socks5://s.corp:1080".into()),
                Route::Direct
            ]
        );
        assert_eq!(parse(""), vec![Route::Direct]);
        assert_eq!(parse("WEIRD x; DIRECT"), vec![Route::Direct]);
    }

    #[test]
    fn a_typical_script_is_run() {
        let script = r#"
            function FindProxyForURL(url, host) {
                if (isPlainHostName(host) || dnsDomainIs(host, ".intranet.test")) return "DIRECT";
                if (shExpMatch(url, "*/downloads/*.iso")) return "PROXY iso.proxy:3128";
                if (isInNet("10.1.2.3", "10.0.0.0", "255.0.0.0") && dnsDomainLevels(host) > 1)
                    return "PROXY proxy.corp:8080; DIRECT";
                return "DIRECT";
            }"#;
        assert_eq!(route(script, "http://intranet/a"), vec![Route::Direct]);
        assert_eq!(
            route(script, "https://wiki.intranet.test/x"),
            vec![Route::Direct]
        );
        assert_eq!(
            route(script, "http://mirror.example.org/downloads/os.iso"),
            vec![Route::Proxy("http://iso.proxy:3128".into())]
        );
        assert_eq!(
            route(script, "https://cdn.example.org/a.zip")[0],
            Route::Proxy("http://proxy.corp:8080".into())
        );
    }

    #[test]
    fn helpers_behave() {
        let check = |expr: &str| {
            let script = format!(
                "function FindProxyForURL(u, h) {{ return ({expr}) ? 'DIRECT' : 'PROXY no:1'; }}"
            );
            route(&script, "http://x.test/") == vec![Route::Direct]
        };
        assert!(check("localHostOrDomainIs('www', 'www.example.org')"));
        assert!(!check(
            "localHostOrDomainIs('www.other.org', 'www.example.org')"
        ));
        assert!(check(
            "isInNet('192.168.1.20', '192.168.0.0', '255.255.0.0')"
        ));
        assert!(!check("isInNet('10.0.0.1', '192.168.0.0', '255.255.0.0')"));
        assert!(check("convert_addr('104.16.41.2') === 1745889538"));
        assert!(check(
            "shExpMatch('a.b.c', 'a.?.c') && !shExpMatch('abc', 'a?')"
        ));
        assert!(check(
            "isResolvable('localhost') && dnsResolve('localhost') === '127.0.0.1'"
        ));
        assert!(check(
            "typeof myIpAddress() === 'string' && myIpAddress().split('.').length === 4"
        ));
        assert!(check("weekdayRange('SUN', 'SAT') && timeRange(0, 23)"));
        assert!(check("dateRange('JAN', 'DEC')"));
    }

    /// The examples of the functions' own definition, each on a day it holds and one it doesn't.
    #[test]
    fn date_ranges_are_read_as_defined() {
        let on = |day: &str, expr: &str| {
            let script = format!(
                "var Real = Date; Date = function () {{ return new Real('{day}T12:00:00'); }};
                 function FindProxyForURL(u, h) {{ return ({expr}) ? 'DIRECT' : 'PROXY no:1'; }}"
            );
            route(&script, "http://x.test/") == vec![Route::Direct]
        };
        for (expr, holds, not) in [
            ("dateRange(1)", "2026-07-01", "2026-07-02"),
            ("dateRange(1, 15)", "2026-07-15", "2026-07-16"),
            ("dateRange(24, 'DEC')", "2026-12-24", "2026-12-25"),
            ("dateRange(24, 'DEC')", "2027-12-24", "2026-11-24"),
            ("dateRange(24, 'DEC', 1995)", "1995-12-24", "1996-12-24"),
            ("dateRange('JAN', 'MAR')", "2026-03-31", "2026-04-01"),
            ("dateRange(1, 'JUN', 15, 'AUG')", "2026-08-15", "2026-08-16"),
            (
                "dateRange(1, 'JUN', 1995, 15, 'AUG', 1995)",
                "1995-06-01",
                "1996-06-01",
            ),
            (
                "dateRange('OCT', 1995, 'MAR', 1996)",
                "1996-01-20",
                "1996-04-01",
            ),
            ("dateRange(1995)", "1995-05-05", "1996-05-05"),
            ("dateRange(1995, 1997)", "1997-12-31", "1998-01-01"),
            ("dateRange('NOV', 'FEB')", "2026-01-05", "2026-03-05"),
        ] {
            assert!(on(holds, expr), "{expr} on {holds}");
            assert!(!on(not, expr), "{expr} on {not}");
        }
        assert!(!on("2026-07-01", "dateRange(1, 'JUL', 2)"));
    }

    /// Of a secure address the script gets the server only; another path of a plain one is
    /// asked about for itself.
    #[test]
    fn a_secure_address_stays_private() {
        let script = "function FindProxyForURL(u, h) { return 'PROXY ' + encodeURIComponent(u); }";
        let given = |url: &str| match &route(script, url)[..] {
            [Route::Proxy(p)] => p.trim_start_matches("http://").to_owned(),
            other => panic!("{other:?}"),
        };
        let secure = "https%3A%2F%2Fa.test%3A8443%2F";
        assert_eq!(given("https://me:pw@a.test:8443/private?key=1#x"), secure);
        let plain = "http%3A%2F%2Fa.test%2F";
        assert_eq!(
            given("http://me:pw@a.test/one?x=1#y"),
            format!("{plain}one%3Fx%3D1")
        );
        assert_eq!(given("http://a.test/two"), format!("{plain}two"));
    }

    #[test]
    fn a_broken_script_is_an_error() {
        assert!(
            routes(
                &Arc::from("this is not javascript ("),
                &Url::parse("http://x/").unwrap()
            )
            .is_err()
        );
        assert!(routes(&Arc::from("var x = 1;"), &Url::parse("http://x/").unwrap()).is_err());
    }

    #[test]
    fn a_script_kept_waiting_by_a_busy_computer_isnt_stopped() {
        let now = Instant::now();
        let past = now - Duration::from_secs(1);
        let later = now + Duration::from_secs(1);
        // Its time is up but it has barely run: the computer was busy, not the script.
        assert!(!runaway(3, now, past));
        // Busy and past its time: a runaway.
        assert!(runaway(RUNAWAY_WORK, now, past));
        // Busy but still within its time.
        assert!(!runaway(RUNAWAY_WORK * 10, now, later));
    }

    #[test]
    fn a_runaway_script_is_stopped() {
        let fails = |body: &str| {
            let script = format!("function FindProxyForURL(u, h) {{ {body} }}");
            routes(&Arc::from(script), &Url::parse("http://x/").unwrap()).unwrap_err()
        };
        // Endless, even catching what stops it: stopped at the time limit.
        let started = Instant::now();
        let e = fails("for (;;) { try { for (;;) {} } catch (e) {} }");
        assert!(e.contains("interrupted"), "{e}");
        assert!(started.elapsed() < TIME_LIMIT * 3);
        // Ever more memory: stopped at the memory limit.
        let e = fails("var a = []; for (;;) a.push(new Array(1e5).fill(1.5)); return 'DIRECT';");
        assert!(e.contains("out of memory"), "{e}");
        let e = fails("var b = new ArrayBuffer(1 << 30); return 'DIRECT';");
        assert!(e.contains("out of memory"), "{e}");
        let e = fails("var s = 'x'; for (;;) s += s; return 'DIRECT';");
        assert!(e.contains("memory") || e.contains("too long"), "{e}");
        // Endless recursion: stopped at the stack limit.
        let e = fails("function f(n) { return f(n + 1) + 1; } return f(0);");
        assert!(e.contains("stack"), "{e}");
        // The script itself endless, before FindProxyForURL is called.
        assert!(
            routes(
                &Arc::from("while (true) {}"),
                &Url::parse("http://x/").unwrap()
            )
            .is_err()
        );
    }
}
