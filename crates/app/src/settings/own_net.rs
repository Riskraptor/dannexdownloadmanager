//! How DDM downloads its own files (its helpers, its updates, a crash report's symbols): the
//! settings' proxy, DNS and network adapter, shared with the whole process; yt-dlp's cookies.

use super::*;

/// The proxy DDM's own downloads go through (its helpers, its updates, a crash report's
/// symbols): Options → Proxy / Socks, kept in step by the app ([`share_proxy`]); Windows' own
/// settings in a process without them (the crash monitor).
static OWN_PROXY: std::sync::RwLock<Option<mdm_engine::Proxy>> = std::sync::RwLock::new(None);
/// The same for Options → Connection → DNS ([`share_dns`]).
static OWN_DNS: std::sync::RwLock<Option<mdm_engine::DnsChoice>> = std::sync::RwLock::new(None);

/// Keep [`own_net`] on the settings' proxy (cheap when it didn't change).
pub fn share_proxy(proxy: mdm_engine::Proxy) {
    // yt-dlp and gallery-dl go through it too (#363).
    mdm_tools::proc::set_proxy(proxy.clone());
    if OWN_PROXY.read().unwrap().as_ref() != Some(&proxy) {
        *OWN_PROXY.write().unwrap() = Some(proxy);
    }
}

/// Keep [`own_net`] on the settings' DNS (cheap when it didn't change), and the helpers' relay
/// (#35: the servers of video pages and galleries are looked up with it while an adapter is
/// chosen).
pub fn share_dns(dns: mdm_engine::DnsChoice) {
    if OWN_DNS.read().unwrap().as_ref() != Some(&dns) {
        *OWN_DNS.write().unwrap() = Some(dns.clone());
    }
    mdm_tools::proc::set_dns(dns);
}

static OWN_ROUTE: std::sync::RwLock<mdm_engine::Route> =
    std::sync::RwLock::new(mdm_engine::Route::Any);

/// Keep [`own_net`], yt-dlp and the media-server checks on the chosen network adapter as it is
/// now (#35; the adapter watch in `netwatch`).
pub fn share_route(route: mdm_engine::Route) {
    if *OWN_ROUTE.read().unwrap() != route {
        *OWN_ROUTE.write().unwrap() = route.clone();
    }
    mdm_tools::proc::set_route(route);
}

/// Everything DDM fetches by itself goes as `s` says from now on, through `route`: shared before
/// anything is fetched (as DDM starts, as Options are applied, at every tick). The adapter comes
/// first: a proxy's configuration script is itself fetched through it.
pub fn share_net(s: &Settings, route: mdm_engine::Route) {
    share_route(route);
    share_proxy(s.proxy());
    share_dns(s.dns());
    share_video_cookies(s);
    share_song_covers(s);
    share_site_cookies(s);
}

impl Settings {
    /// Options → Sites Logins → Cookies for video sites, as yt-dlp is given it (None: off, or
    /// a browser yt-dlp doesn't read).
    pub fn video_cookies(&self) -> Option<mdm_tools::proc::BrowserCookies> {
        mdm_tools::proc::BrowserCookies::new(&self.video_cookies, &self.video_cookies_profile)
    }
}

/// Keep every yt-dlp run on Options' cookies for video sites (cheap when they didn't change).
pub fn share_video_cookies(s: &Settings) {
    mdm_tools::proc::set_browser_cookies(s.video_cookies());
}

/// Keep the videos saved as songs on the choice whether they get a cover.
pub fn share_song_covers(s: &Settings) {
    mdm_tools::video::covers(s.song_covers);
}

/// The network adapter DDM's connections go through now (#35).
pub fn own_route() -> mdm_engine::Route {
    OWN_ROUTE.read().unwrap().clone()
}

/// How DDM downloads its own files: its engine, as itself, through the user's proxy, DNS and
/// network adapter.
pub fn own_net() -> mdm_engine::Options {
    let proxy = OWN_PROXY
        .read()
        .unwrap()
        .clone()
        .unwrap_or(mdm_engine::Proxy::System);
    mdm_engine::Options {
        dns: OWN_DNS.read().unwrap().clone().unwrap_or_default(),
        route: own_route(),
        ..mdm_tools::net(proxy)
    }
}
