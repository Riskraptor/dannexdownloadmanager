//! The system's proxy ("Use system settings"): Windows' own setting on Windows; macOS' settings or
//! the session's `https_proxy`, `http_proxy` and `all_proxy` elsewhere, as reqwest reads them.
//!
//! On Windows those variables aren't the system's setting: a developer's tool or a script left
//! them, for programs of the command line. Windows' other programs don't follow them, and neither
//! does DDM: with one set, it went through a proxy that Windows' settings show nowhere (and that
//! was often gone).

use url::Url;

/// The system's proxy as Options shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemProxy {
    /// `http://host:port` (or `socks5://…`), never with its login.
    pub address: String,
    /// The variable of the session it comes from; None: the system's settings.
    pub variable: Option<&'static str>,
}

/// The system's proxy for `url`; None: straight to the server.
pub fn system_proxy(url: &Url) -> Option<String> {
    #[cfg(windows)]
    {
        windows()?.of(url)
    }
    #[cfg(not(windows))]
    {
        let uri: http::Uri = url.as_str().parse().ok()?;
        hyper_util::client::proxy::matcher::Matcher::from_system()
            .intercept(&uri)
            .map(|i| i.uri().to_string())
    }
}

/// `builder`, whose requests each go through the system's proxy for their address.
pub fn through_system_proxy(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    #[cfg(windows)]
    {
        let set = windows();
        let of = move |url: &Url| set.as_ref()?.of(url);
        builder.no_proxy().proxy(reqwest::Proxy::custom(of))
    }
    // reqwest's own reading.
    #[cfg(not(windows))]
    {
        builder
    }
}

/// The system's proxy for most addresses and where it comes from, for Options; None: none is set.
pub fn system_proxy_set() -> Option<SystemProxy> {
    let any = Url::parse("https://example.com/").ok()?;
    let mut address = Url::parse(&system_proxy(&any)?).ok()?;
    let _ = address.set_username("");
    let _ = address.set_password(None);
    // The order they count in.
    let variables = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"];
    let variable = variables
        .into_iter()
        .find(|v| !cfg!(windows) && std::env::var_os(v).is_some_and(|v| !v.is_empty()));
    Some(SystemProxy {
        address: address.as_str().trim_end_matches('/').to_owned(),
        variable,
    })
}

/// Windows' setting as it is now (Settings → Network → Proxy); None when it is off.
#[cfg(windows)]
fn windows() -> Option<Setting> {
    let key = windows_registry::CURRENT_USER
        .open("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .ok()?;
    if key.get_u32("ProxyEnable").ok()? == 0 {
        return None;
    }
    let bypass = key.get_string("ProxyOverride").unwrap_or_default();
    Some(Setting::read(&key.get_string("ProxyServer").ok()?, &bypass))
}

/// Windows' setting, read.
#[cfg(any(windows, test))]
#[derive(Debug, Default, PartialEq, Eq)]
struct Setting {
    http: Option<String>,
    https: Option<String>,
    /// The addresses reached without it, as Windows writes them: `*.example.com`, `10.*`,
    /// `<local>` (names without a dot).
    bypass: Vec<String>,
}

#[cfg(any(windows, test))]
impl Setting {
    /// `server`: `host:port` for everything, or one for each protocol
    /// (`http=host:port;https=host:port;socks=host:port`). `bypass`: separated by `;`.
    fn read(server: &str, bypass: &str) -> Setting {
        let entries = || server.split([';', ' ']).map(str::trim);
        // A proxy without a scheme is an HTTP one, whatever it is for; `socks=` is SOCKS 4, as
        // Windows' own programs take it.
        let with = |scheme: &str, proxy: &str| {
            (!proxy.is_empty()).then(|| match proxy.contains("://") {
                true => proxy.to_owned(),
                false => format!("{scheme}://{proxy}"),
            })
        };
        let given = |name: &str, scheme: &str| {
            entries().find_map(|e| {
                let (n, proxy) = e.split_once('=')?;
                n.trim()
                    .eq_ignore_ascii_case(name)
                    .then(|| with(scheme, proxy.trim()))?
            })
        };
        let all = entries()
            .find(|e| !e.contains('='))
            .and_then(|e| with("http", e))
            .or_else(|| given("socks", "socks4"));
        Setting {
            http: given("http", "http").or_else(|| all.clone()),
            https: given("https", "http").or(all),
            bypass: bypass
                .split([';', ' '])
                .map(|e| e.trim().to_ascii_lowercase())
                .filter(|e| !e.is_empty())
                .collect(),
        }
    }

    fn of(&self, url: &Url) -> Option<String> {
        let proxy = match url.scheme() {
            "http" => self.http.as_ref(),
            "https" => self.https.as_ref(),
            _ => None,
        }?;
        (!self.goes_without(url)).then(|| proxy.clone())
    }

    fn goes_without(&self, url: &Url) -> bool {
        let Some(host) = url.host_str() else {
            return true;
        };
        let has = |what: &str| self.bypass.iter().any(|e| e == what);
        // This computer's own addresses, unless the setting says otherwise, as in browsers.
        if super::is_this_computer(host) {
            return !has("<-loopback>");
        }
        let local = !host.contains(['.', ':']);
        if local && has("<local>") {
            return true;
        }
        let host = host.trim_matches(['[', ']']);
        self.bypass.iter().any(|entry| {
            let (scheme, entry) = match entry.split_once("://") {
                Some((s, rest)) => (Some(s), rest),
                None => (None, entry.as_str()),
            };
            // `host:port`, but not an IPv6 address's last group.
            let (name, port) = match entry.rsplit_once(':') {
                Some((n, p)) if !n.contains(':') || n.ends_with(']') => (n, p.parse().ok()),
                _ => (entry, None::<u16>),
            };
            scheme.is_none_or(|s| s == url.scheme())
                && port.is_none_or(|p| url.port_or_known_default() == Some(p))
                && matches(name.trim_matches(['[', ']']), host)
        })
    }
}

/// `text` against `pattern`, whose `*` stand for anything.
#[cfg(any(windows, test))]
fn matches(pattern: &str, text: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut text) = text.strip_prefix(start) else {
        return false;
    };
    let mut parts = rest.split('*').peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return text.ends_with(part);
        }
        match text.find(part) {
            Some(at) => text = &text[at + part.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(set: &Setting, url: &str) -> Option<String> {
        set.of(&Url::parse(url).unwrap())
    }

    #[test]
    fn windows_one_proxy_is_for_every_address() {
        let set = Setting::read("127.0.0.1:8080", "");
        for url in ["http://a.test/x", "https://a.test/x"] {
            assert_eq!(of(&set, url).as_deref(), Some("http://127.0.0.1:8080"));
        }
        assert_eq!(of(&set, "ftp://a.test/x"), None);
        let set = Setting::read("socks5://10.0.0.1:1080", "");
        let got = of(&set, "https://a.test/x");
        assert_eq!(got.as_deref(), Some("socks5://10.0.0.1:1080"));
        assert_eq!(Setting::read("", ""), Setting::default());
    }

    /// Windows' older form, which DDM read as no proxy at all.
    #[test]
    fn windows_one_proxy_for_each_protocol() {
        let set = Setting::read("http=one:80;https=two:443;socks=three:1080", "");
        assert_eq!(of(&set, "http://a.test/").as_deref(), Some("http://one:80"));
        let https = of(&set, "https://a.test/");
        assert_eq!(https.as_deref(), Some("http://two:443"));
        // Only SOCKS given: for both.
        let set = Setting::read("ftp=x:21;socks=three:1080", "");
        let https = of(&set, "https://a.test/");
        assert_eq!(https.as_deref(), Some("socks4://three:1080"));
        let set = Setting::read("http=one:80", "");
        assert_eq!(of(&set, "https://a.test/"), None);
    }

    #[test]
    fn windows_exceptions_go_without_it() {
        let list = "*.example.com;10.*; 192.168.*.5;<local>;files.test:8080;https://only.test";
        let set = Setting::read("p:1", list);
        let without = |url: &str| of(&set, url).is_none();
        for url in [
            "https://a.example.com/",
            "http://10.1.2.3/",
            "http://192.168.7.5/",
            "http://printer/",
            "http://files.test:8080/",
            "https://only.test/",
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://[::1]/",
        ] {
            assert!(without(url), "{url}");
        }
        for url in [
            "https://example.com/",
            "http://110.1.2.3/",
            "http://192.168.7.6/",
            "http://files.test/",
            "http://only.test/",
            "https://a.example.com.evil.test/",
        ] {
            assert!(!without(url), "{url}");
        }
        let set = Setting::read("p:1", "<-loopback>");
        assert!(of(&set, "http://localhost/").is_some());
        assert!(of(&set, "http://printer/").is_some());
    }
}
