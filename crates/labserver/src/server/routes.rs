//! Every route the lab server answers, listed in one place.

use super::*;

/// The server's routes: those answered from memory (pages, streams, the web sites), logged by
/// `log_simple`; the files, the redirects and the log; the fake debrid services, feeds and
/// Metalinks; and every other address to the fake Google Drive, by its Host header.
pub(super) fn routes(shared: &Arc<Shared>) -> Router {
    // Routes answered from memory, logged by `log_simple`.
    let simple = Router::new()
        .route("/page", get(pages::page))
        .route("/leadon", get(pages::leadon))
        .route("/formpage", get(pages::formpage))
        .route("/cookie", get(pages::cookie))
        .route("/assets/{file}", get(pages::asset))
        .route("/media/{*path}", get(media::media))
        .route("/hls/master.m3u8", get(streams::hls_master))
        .route("/hls/{track}/{file}", get(streams::hls_file))
        .route("/dash/manifest.mpd", get(streams::dash_manifest))
        .route("/dash/protected.mpd", get(streams::dash_protected))
        .route("/dash/{rep}/{file}", get(streams::dash_file))
        .route("/hls2/playlist", get(streams::hls2_playlist))
        .route("/hls2/seg", get(streams::hls2_segment))
        .route("/hls2/config", get(streams::hls2_config))
        .route("/dash2/manifest", get(streams::dash2_manifest))
        .route("/dash2/{rep}/{file}", get(streams::dash_file))
        // A streaming site's one-time page and its disguised stream (`tube`).
        .route("/tube/_stream", get(tube::page))
        .route("/tube/{id}/{file}", get(tube::file))
        // Every kind of web player, its media on another origin (`players`).
        .route("/players/", get(crate::players::index))
        .route("/players/list.json", get(crate::players::list))
        .route("/players/sw.js", get(crate::players::worker))
        .route("/players/key/{id}", get(crate::players::key))
        .route("/players/m/{*rest}", get(crate::players::media))
        .route("/players/{name}", get(crate::players::page))
        // What a browser's extension must catch as the browser does (`catch`).
        .route("/catch/sw", get(crate::catch::worker_page))
        .route("/catch/sw.js", get(crate::catch::worker))
        .route("/catch/srcdoc", get(crate::catch::srcdoc_page))
        .route("/catch/button", get(crate::catch::button_page))
        // A social site's post whose API answers name its streams (`pagedata`).
        .route("/page-data/post", get(crate::pagedata::post))
        .route(
            "/page-data/api/graphql",
            get(crate::pagedata::graphql).post(crate::pagedata::graphql),
        )
        .route("/page-data/api/feed", get(crate::pagedata::feed))
        // A small web site for the site grabber's tests (`site`).
        .route("/robots.txt", get(crate::site::robots))
        .route("/site/", get(crate::site::index))
        .route("/site/{*path}", get(crate::site::path))
        // A web site to save for offline reading (`web`).
        .route("/web/", get(crate::web::index))
        .route("/web/{*path}", get(crate::web::path))
        // A made-up film service, as The Movie Database (`films`).
        .route("/3/search/{kind}", get(crate::films::search))
        .route("/3/trending/all/week", get(crate::films::trending))
        .route("/3/{kind}/{id}", get(crate::films::details))
        .route("/3/tv/{id}/season/{n}", get(crate::films::season))
        .route("/t/p/{size}/{name}", get(crate::films::picture))
        // A channel, its playlists, their videos and captions (`lists`).
        .route("/on-air/{name}/{file}", get(crate::on_air::file))
        .route("/lists/channel", get(crate::lists::channel))
        .route("/lists/playlist", get(crate::lists::playlist))
        .route("/lists/watch", get(crate::lists::watch))
        .route("/lists/captions.vtt", get(crate::lists::captions))
        .route("/lists/captions.srt", get(crate::lists::captions))
        .route("/lists/cover.png", get(crate::lists::cover))
        // A file host's download page with a fresh signed link (Refresh download address).
        .route("/fresh", get(fresh))
        .route_layer(axum::middleware::from_fn_with_state(
            shared.clone(),
            log_simple,
        ));
    Router::new()
        .route("/", get(help))
        .route("/gen/{size}", get(generated))
        .route("/gen/{size}/{*name}", get(generated))
        .route("/form/{size}", any(form))
        .route("/form/{size}/{*name}", any(form))
        .route("/files/{*name}", get(files))
        .route("/redirect", get(redirect))
        .route("/hop", get(hop))
        .route("/fresh/go", get(fresh_go))
        .route("/_log", get(get_log).delete(clear_log))
        // A fake Real-Debrid (#44, `debrid`).
        .route("/rd/rest/1.0/user", get(debrid::user))
        .route("/rd/rest/1.0/hosts/domains", get(debrid::domains))
        .route("/rd/rest/1.0/unrestrict/link", post(debrid::unrestrict))
        .route("/rd/rest/1.0/disable_access_token", get(debrid::disable))
        .route("/rd/oauth/v2/device/code", get(debrid::device_code))
        .route(
            "/rd/oauth/v2/device/credentials",
            get(debrid::device_credentials),
        )
        .route("/rd/oauth/v2/token", post(debrid::token))
        // A fake AllDebrid and a fake Premiumize (#44 phase 2).
        .route("/ad/v4/user", get(debrid::ad_user))
        .route("/ad/v4/hosts/domains", get(debrid::ad_domains))
        .route("/ad/v4/link/unlock", post(debrid::ad_unlock))
        .route("/ad/v4/link/delayed", post(debrid::ad_delayed))
        .route("/ad/v4.1/pin/get", get(debrid::ad_pin))
        .route("/ad/v4/pin/check", post(debrid::ad_pin_check))
        .route("/pm/api/account/info", get(debrid::pm_account))
        .route("/pm/api/services/list", get(debrid::pm_services))
        .route("/pm/api/transfer/directdl", post(debrid::pm_directdl))
        // Torrents through the fake services (#44, `debrid_torrents`).
        .route(
            "/rd/rest/1.0/torrents/addMagnet",
            post(crate::debrid_torrents::rd_add),
        )
        .route(
            "/rd/rest/1.0/torrents/info/{id}",
            get(crate::debrid_torrents::rd_info),
        )
        .route(
            "/rd/rest/1.0/torrents/selectFiles/{id}",
            post(crate::debrid_torrents::rd_select),
        )
        .route(
            "/rd/rest/1.0/torrents/delete/{id}",
            axum::routing::delete(crate::debrid_torrents::rd_delete),
        )
        .route(
            "/ad/v4/magnet/upload",
            post(crate::debrid_torrents::ad_upload),
        )
        .route(
            "/ad/v4.1/magnet/status",
            post(crate::debrid_torrents::ad_status),
        )
        .route(
            "/ad/v4/magnet/files",
            post(crate::debrid_torrents::ad_files),
        )
        .route(
            "/ad/v4/magnet/delete",
            post(crate::debrid_torrents::ad_delete),
        )
        .route(
            "/pm/api/transfer/create",
            post(crate::debrid_torrents::pm_create),
        )
        .route(
            "/pm/api/transfer/list",
            get(crate::debrid_torrents::pm_list),
        )
        .route(
            "/pm/api/folder/list",
            get(crate::debrid_torrents::pm_folder),
        )
        .route(
            "/pm/api/transfer/delete",
            post(crate::debrid_torrents::pm_delete),
        )
        .route(
            "/pm/api/cache/check",
            post(crate::debrid_torrents::pm_cache_check),
        )
        // A fake TorBox: web downloads and torrents (`debrid_torrents`).
        .route("/tb/v1/api/user/me", get(crate::debrid_torrents::tb_user))
        .route(
            "/tb/v1/api/user/auth/device/start",
            get(crate::debrid_torrents::tb_device_start),
        )
        .route(
            "/tb/v1/api/user/auth/device/token",
            post(crate::debrid_torrents::tb_device_token),
        )
        .route(
            "/tb/v1/api/webdl/hosters",
            get(crate::debrid_torrents::tb_hosters),
        )
        .route(
            "/tb/v1/api/webdl/createwebdownload",
            post(crate::debrid_torrents::tb_web_create),
        )
        .route(
            "/tb/v1/api/torrents/createtorrent",
            post(crate::debrid_torrents::tb_torrent_create),
        )
        .route(
            "/tb/v1/api/torrents/checkcached",
            get(crate::debrid_torrents::tb_checkcached),
        )
        .route(
            "/tb/v1/api/{kind}/mylist",
            get(crate::debrid_torrents::tb_list),
        )
        .route(
            "/tb/v1/api/{kind}/requestdl",
            get(crate::debrid_torrents::tb_requestdl),
        )
        .route(
            "/tb/v1/api/webdl/controlwebdownload",
            post(crate::debrid_torrents::tb_control),
        )
        .route(
            "/tb/v1/api/torrents/controltorrent",
            post(crate::debrid_torrents::tb_control),
        )
        .route("/_debrid/torrents", get(crate::debrid_torrents::held))
        // RSS feeds for the app's RSS tests (#39, `feeds`).
        .route("/rss/shows.xml", get(crate::feeds::shows))
        .route("/rss/dir.xml", get(crate::feeds::dir))
        .route("/rss/files/{name}", get(crate::feeds::file))
        // A podcast's feed for the app's subscription tests (`podcast`).
        .route("/podcast/feed.xml", get(crate::podcast::feed))
        // Metalink documents of /gen files (`metalinks`).
        .route("/metalink/{name}", get(crate::metalinks::document))
        .route(
            "/mirrorbrain/{size}/{*name}",
            get(crate::mirrors::redirector),
        )
        .merge(simple)
        // Every other address: the fake Google Drive's, by the Host header (`drive`).
        .fallback(drive::handle)
        .with_state(shared.clone())
}
