# Options audit: every setting, where it is changed, where it is read

A developer's map, written for the 2.3 audit "every option works end to end". For each setting a
person can change: where they change it, the code that reads it, and how it was proven to take
effect. Kept by hand: when you add a setting, add its row, and a test that shows its effect.

How the audit was done:

- Every field of `Settings` (`crates/app/src/settings.rs`, with the flattened `NetSettings`,
  `DataPlan` and `SearchSettings`) was listed, and every reader of each found with a search for
  `.field` across `crates/` (outside the settings module, Options and tests). A setting with no
  reader, or read only by Options, was looked at by hand. A helper's readers count for its fields
  (`proxy()`, `dns()`, `connections_for()`, `site_login()`, `torrent_config()`...).
- For each reader: is it read when it is used (a download's start, each frame, each message),
  or only at start? Does it handle every value Options offers? Does every other side that needs
  it (the native host, the extension, the remote control, the command line) receive it?
- The restart: every setting changed from its default, saved to the list file as DDM saves it
  and read back as DDM reads it at start (`store::tests::every_setting_survives_the_list_file`).
  DDM has no settings Import/Export: Tasks → Import and Export carry downloads, not settings.

What it found (December 2026): 182 settings (161 fields of `Settings`, 3 of `NetSettings`, 13
of its `DataPlan`, 5 of `SearchSettings`), 7 of them not choices but what DDM asked or showed
once. Every choice has a reader, none is read only at start while Options says it applies at
once (the two read at start say so: the renderer and the Speed Limiter's "on at start"), and
every one survives the restart. Ten faults, all fixed: two command-line flags ignored in the
default flow, the command line's downloads without Options' network, two settings with no control
in Options, two settings whose one fetch at start never came back, a server run saving its own
values over the user's, the native host missing a list an editor saved, and one latent merge
fault (below).

"Live" below means the change takes effect without a restart: read each frame, at each use, or
acted on when Options closes with OK (`App::apply_options`).

## What was found broken, and fixed

| Setting | What was wrong | Fix | Proof |
|---|---|---|---|
| Command line `/p folder`, automation API `dir` and `category` | With **Download File Info** showing (the default), the folder and category given were dropped: the file went to its category's folder. Only `/n` (silent) and Show Download File Info off honoured them. | Download File Info opens in the given folder and category and keeps them when the address answers with the file's name (`dialogs::given_place`, `FileInfo::place_of`); "Always save … to this folder" starts unticked for it, so `/p` never changes the category's folder. The silent path uses the same helper. | `dialogs::tests::download_file_info_opens_in_the_folder_the_command_line_gave` |
| Proxy / Socks → Use a configuration script | The script was fetched once, at start and on Options → OK. Fetched before the network was up (DDM starting with the computer), it never came: every download used the system's proxy for the whole run. A script changed on the network was never read again. | Asked for again every 30 s until it comes, and read again every hour (`pacfetch::tick`, each frame while the mode is on). | `pacfetch::tests::a_script_is_asked_again_until_it_arrives_then_now_and_then`, `a_script_missing_at_first_arrives_later` |
| Accounts → Download supported file-host links through these accounts | The services' host lists were asked for only when the accounts or the network settings changed. When that one ask failed (no network at start), no link went through an account until Options changed. | Asked for again every 2 minutes while one is missing, and once a day after (`watch::hosts_due`, `debrid_tick`). | `app::tests::debrid_hosts_tests::host_lists_missing_are_asked_for_again` |
| `--headless` run's own settings | A server run sets the remote control on, its port and address (flags, environment), and turns off Show Download File Info, Download complete and the language question. Those were saved into the list: DDM with its window on the same data folder, or a later run without the flags, found the user's Options changed. | The list keeps the user's values (`headless::Overrides`, `App::settings_to_save`). | `headless::tests::a_server_run_keeps_its_own_settings_out_of_the_list` |
| Options → OK with a password (proxy, Sites Logins, VirusTotal key, debrid accounts) | Latent: `merge_changes` compared the settings as JSON, where Windows seals each secret anew (DPAPI salts it), so every secret-holding key looked changed by the dialog and the dialog's copy always replaced the live one (and each OK sealed every secret twice). Nothing else writes these keys while Options is open today, so no one lost a password; the next writer would have. | Compared as they are (`secrets::prepared`). | `settings::tests::options_ok_compares_secrets_as_they_are` |
| Native host reading Options | A list file with a UTF-8 byte-order mark (saved by an editor) reads in the app but not in the host, which then used its defaults: Options' file types, sites and switches ignored in the browser until DDM saved again. | `CaptureRules::from_list` reads it as the app does. | `mdm_ipc::capture::tests::the_host_reads_a_list_with_a_byte_order_mark`; every capture setting through the real list file: `store::tests::the_browser_host_reads_every_capture_setting_from_the_list_file` |
| Command line `/f name`, automation API `name` | With **Download File Info** showing, the name given was taken for the browser's answer, so the address was never looked up: no size, no resume check. | Only a command from the browser (its own fields: `from_browser`, `browser_waits`, referrer, cookies, size, type) skips the look-up; a name from the command line is kept as one typed in Save As (`FileInfo::edited`) while the look-up runs (`FileInfo::follow_probe`). | `dialogs::tests::a_name_the_command_line_gave_is_kept_and_the_size_looked_up`; by hand: `/d <lab>/gen/3M /f name` shows 3 MB |
| `dannexdownloadmanager-cli get` / `resume` | They ignored Options' proxy (a configuration script too), DNS, network adapter and User-Agent: direct, the system's DNS, the default browser's User-Agent. | The app's own downloads and the command line's start from the same options, `Settings::download_options`; the command line reads them through `mdm_cli::FromApp` (`cliside.rs`: the adapter's route as it is now, a configuration script fetched first). `--dns`, `--adapter`, `-c`, `--one-server` still choose for one download. | `cliside::tests::the_command_line_downloads_as_options_say`, `mdm_cli` `downloads_take_the_apps_proxy_dns_and_user_agent`; by hand: a `get` through a script's proxy (the lab as proxy) with Options' User-Agent in the lab's log |
| `automation_api` | No control in Options: only `dannexdownloadmanager-cli api on/off` switched it. | **Options → Remote → Automation API: let programs on this computer control DDM**, read at each request, so OK applies it at once; the API-off answers (and the MCP server) say where it is. | `tests/options_remote.rs` `the_automation_api_follows_its_check_box_at_once` |
| `remote_relay` | No control in Options: only an edit of the list file set a relay of one's own. | **Options → Remote → Files and reach... → Relay server** (`crate::remote::own_relay`; a box framed in red for what isn't a relay's address); OK starts reach from anywhere again with it (`Remote::set_reach`), and the log names the relay. | `remote::tests::the_relay_server_typed_is_the_one_used`; `tests/options_remote.rs` `the_relay_server_typed_is_asked` (a relay of the test's own on 127.0.0.1 is asked) |

## The table

Abbreviations: **O** Options (its page), **VM** View menu, **DM** Downloads menu, **TM** Tasks
menu, **Tray** the tray icon's menu. "Each start" readers are noted; everything else is live.

### Speed and limits

| Setting | Changed in | Read by | Proven by |
|---|---|---|---|
| `speed_limit_on`, `speed_limit_kb` | DM → Speed Limiter (on/off, Settings...), Tray → Speed Limiter (on, off, a speed) | `Settings::speed_limit` at each download's start (`app/downloads.rs`), `apply_speed_limit` for running ones and torrents (`app/speed.rs`), videos and galleries restarted at the new limit | `model::tests` (a running download's limit), `app::tests::global_cap_tests`, `mdm_tools`' fake gallery helper tests |
| `limiter_on_startup` | Speed Limiter → Settings... | `App::new` (each start, by design) | read once at start, as its name says |
| `global_limit_on`, `global_limit_kb`, `global_only_active` | Speed Limiter → Settings... | `apply_global_limit` each frame (`app/speed.rs`), helpers' share | `app::tests::global_cap_tests` |
| `network.leave_room` | Speed Limiter → Settings... | `app/network.rs` controller each frame | `network` tests |
| `network.metered_hold`, `metered_mb` | O → Connection | `NetSettings::metered_over`, `network_holds` at each start | `network` tests |
| `network.plan.*` (cheap hours, caps, warn) | Scheduler → Data plan | `network/gate.rs`, `scheduler/plan.rs`, `app/network.rs` each frame | `network::plan` tests |
| `limits_on`, `limits_mb`, `limits_hours`, `limits_warn` | O → Connection, Scheduler → Download limits | `app/queues.rs`, `scheduler/limits.rs` each frame; `start()` holds a download while blocked | `scheduler` tests |

### Connections, proxy, DNS, adapter

| Setting | Changed in | Read by | Proven by |
|---|---|---|---|
| `max_connections`, `many_connections`, `conn_exceptions` | O → Connection | `Settings::connections_for` / `connection_limit` at each start (`request_parts`), Why is it slow? | `settings::tests::connection_exceptions_and_proxy`; the engine's own tests honour `max_connections` |
| `proxy_mode`, `proxy_host`, `proxy_port`, `proxy_user`, `proxy_pass`, `proxy_http`, `proxy_https` | O → Proxy / Socks (Advanced / Socks...) | `Settings::proxy` at each start and each frame (`share_proxy`: DDM's own downloads, the video and gallery helpers); engine `download/clients.rs`; torrents through `socks5_proxy` | `settings::tests::connection_exceptions_and_proxy`, `torrents_use_a_socks5_proxy_or_none`; engine proxy tests |
| `proxy_script` | O → Proxy / Socks | `pacfetch` (fetched, now retried), `Settings::proxy` | `pacfetch::tests` (fixed) |
| `proxy_from_browser` | O → Proxy / Socks | `Settings::proxy_for`, `browser_proxy_refused` at each start | `settings` tests; extension `proxy.mjs` |
| `dns_mode`, `dns_provider`, `dns_servers`, `dns_tls_name`, `dns_doh_url`, `dns_nextdns_id`, `dns_fallback` | O → Connection → DNS (Settings...) | `Settings::dns` at each start and each frame (`share_dns`), debrid set-up | `settings::tests`; `mdm_engine::dns` tests |
| `net_adapter` | O → Proxy / Socks → Network adapter | `network_adapter_tick` each frame (`netwatch`), torrents' bind, helpers | `netwatch` tests |
| `ftp_passive` | O → Proxy / Socks | engine `ftp.rs` at each start | engine FTP tests |
| `multi_source` | O → Connection | engine `download/multi.rs`, `sources/discover.rs` | engine sources tests |
| `user_agent` | O → Downloads | `own_user_agent` at each start (`Settings::download_options`: the app's `request_parts` and the command line's `get`), Download File Info's look-up | `settings::tests::the_user_agent_is_automatic_unless_one_is_set` |
| `site_logins` | O → Sites Logins | `Settings::site_login` at each start, Add URL, site grabber | `settings::tests::site_logins_match_by_host_and_path`, `dialogs::tests::add_url_shows_the_sites_logins_entry_for_its_address` |
| `video_cookies`, `video_cookies_profile` | O → Sites Logins → Cookies for video sites | `share_video_cookies` each frame → the video helper | `settings` tests (off by default) |
| `debrid_accounts`, `debrid_on`, `debrid_torrents` | O → Accounts | `debrid_tick` each frame (set-up; host lists now retried), `debrid::Route` at each start, torrents' path | `debrid_hosts_tests` (fixed); `mdm-debrid` tests |

### Adding and finishing downloads

| Setting | Changed in | Read by | Proven by |
|---|---|---|---|
| `show_start_dialog`, `only_add_to_queue` | O → Downloads | `command_goes_on` (`app/incoming.rs`) for each address handed over | by reading; `headless` sets it off for its run only (fixed) |
| `start_immediately` | O → Downloads | Download File Info's early start (`app/downloads.rs`) | by reading |
| `queue_panel_later`, `queue_panel_batch` | O → Downloads | Download Later, Batch download, videos, torrents | by reading |
| `show_complete` | O → Downloads, "Don't show this again" | progress windows (`progress/limits.rs`), `app/windows.rs` | `progress` tests |
| `progress_view`, `progress_tab_limiter`, `progress_tab_completion` | O → Downloads → How the progress window opens | `app/windows.rs` as each progress window opens | `progress` tests |
| `duplicate_action` | O → Downloads | `app/duplicates.rs` (all five answers) | `app::tests::duplicate_tests` |
| `ignore_mtime` | O → Downloads | engine `download/resume.rs` | engine resume tests |
| `virus_check`, `virus_program`, `virus_args`, `virus_types` | O → Downloads → Virus checking | `viruscheck::applies` / `start` as each download finishes | `viruscheck` tests |
| `mark_of_web`, `vt_auto`, `vt_key` | O → Downloads → Virus checking | `safety::Hub::configure` each frame | `safety` tests |
| `category_dirs`, `custom_categories`, `builtin_categories` | O → Save to (New, Edit..., Restore) | `category_dir` at each add, `publish_categories` on OK | `settings::tests::a_folder_saved_into_becomes_the_categorys` and the categories' tests beside it |
| `change_folder_on_last` | O → Save to | Download File Info, Add Metalink, Add torrent | by reading; `/p` no longer changes it (fixed) |
| `set_creation_date` | O → Save to | engine `server_time` | engine plan tests |
| `temp_dir` | O → Save to | `naming::set_temp_dir` each frame | engine naming tests |
| `extract_auto`, `extract_delete`, `extract_subfolder`, `archive_passwords_keep`, `archive_test` | O → Archives | `extractq.rs` per archive (`extract_into`), Link grabber packages | `extractq` tests |
| `grabber_check`, `grabber_hide_pages` | O → Archives | Link grabber as links arrive | by reading |
| `after` | Save to → Convert and send... | `app/after_cmds.rs` as downloads finish | `after` tests |
| `sounds` | O → Sounds | `event_sound` at each event (complete, failed, queue started, queue stopped) | by reading (the log line `sound: …`) |
| `torrent_*` | TM → Torrent settings... | `torrent_config` each tick (network: the next session), `sharing_limits`, `torrent_upload_limit` | `settings::tests::torrents_use_a_socks5_proxy_or_none` |

### Browser integration (app ↔ native host ↔ extension)

The native host reads these from the list file at every message (`CaptureRules::load`), and the
extension asks for them again when a page loads (its copy older than 15 s), when the browser's
window gets the focus back (older than 5 s, coming from DDM's Options) and at a download (older
than a minute) (`extension/background/rules.js`). The host checks every download offered again
with its own fresh reading, so a stale copy in the extension can't take a file Options refuses.

| Setting | Changed in | Read by | Proven by |
|---|---|---|---|
| `advanced_integration`, `browsers`, `custom_browsers` | O → General (Add browser...) | `CaptureRules::captures` in the host | `store::tests::the_browser_host_reads_every_capture_setting_from_the_list_file`, `mdm_ipc::capture` tests, `nmhost` tests |
| `auto_types`, `excluded_sites`, `excluded_addresses`, `capture_min_kb` | O → File types | host `accepts` / `too_small`; extension `capture.js`; clipboard (`auto_types`) | the same, extension `capture.mjs`, `refusals.mjs` |
| `capture_opened` | O → General → Keys... | host `opened` → extension `opened.js` | the same, extension tests |
| `key_prevent`, `key_force`, `key_take` | O → General → Keys..., the extension's options page | host `click_keys` → `page.js`; the extension's page sets them through the app (`click_keys` command) | the same, `settings::tests::the_browser_host_reads_what_options_saves`, extension `options-general.mjs` |
| `browser_menu_hidden` | O → General → Customize DDM menu items | host `menu_shown` → `menus.js` | the same, extension `options-general.mjs` |
| `tab_sites` | O → General → Customize DDM menu items; Link grabber → Choose sites... | host `tabSites` → `open-tabs.js` | the same, extension `open-tabs.mjs` |
| `video_panel*` | O → General → Download panels | host `panel_on` and its answer → `video.js` | the same, extension `options-general.mjs` |

### Windows and the look

| Setting | Changed in | Read by | Proven by |
|---|---|---|---|
| `launch_on_startup` | O → General | `apply_options` (writes the Run key / autostart entry); read back from the system at each start | by reading |
| `clipboard_autostart` | O → General | `watch_clipboard` each frame | `app::tests::beside_window_tests` (`clipboard_catches`) |
| `confirm_delete` | O → General, "Don't show this again" | Delete | by reading |
| `close_to_tray`, `minimize_to_tray` | O → General | `app/tray_icon.rs` each frame, progress windows | `settings::tests` (default), `store` tests (Minimize's one-time upgrade), `app::tests::tray_toggle_tests` |
| `regional` | O → Regional | `regional::set` on OK and at start | `regional` tests |
| `remote_on`, `remote_port`, `remote_listen`, `lan_boost` | O → Remote | `remote::config`, `lan::config` applied on OK | `app::remote` tests, `mdm-remote`, `mdm-lan` |
| `remote_anywhere` | O → Remote (phone pairing) | `remote::reach` on OK | `mdm-reach` tests |
| `remote_relay` | O → Remote → Files and reach... → Relay server | `remote::reach` on OK (`Remote::set_reach`) | `remote::tests::the_relay_server_typed_is_the_one_used`, `tests/options_remote.rs` |
| `automation_api` | O → Remote, `dannexdownloadmanager-cli api on/off` | `app/incoming.rs` and `search_cmds.rs` for each request that isn't the remote's | `tests/options_remote.rs` |
| `dark_mode_support`, `always_dark`, `theme`, `theme_looks`, `density`, `interface_size`, `smooth_text`, `list_font`, `list_bold_names`, `language` | VM | the menu's command applies it at once (`app/commands.rs`, `view_menu.rs`) | `settings::tests` (round trips), `theme`/`scale` tests |
| `renderer` | VM → Draw with | `main.rs` at the next start (the menu says so) | `renderer` tests |
| `toolbar_small`, `toolbar_labels`, `toolbar_buttons`, `toolbar_icons` | VM → Toolbar (Customize...) | `app/paint.rs` each frame | `settings::tests::toolbar_and_tray_icon_choices_default_to_the_look_before_them` |
| `tray_icon`, `tray_style`, `tray_speed`, `taskbar_progress`, `notify_complete` | VM → DDM tray icon, Tray → Notify | `app/tray_icon.rs`, `frame.rs` each frame | the same test, `tray` tests |
| `drop_target`, `drop_target_pos` | TM → Show drop target | `drop_target` each frame | by reading |
| `double_click_open` | the list's right-click → On double click | the list | by reading |
| `update_check` | Help → Check for updates | `auto_update_check` each frame | `help` tests |
| `show_categories`, `branches`, `view`, `categories_width`, `window`, `window_pixels`, `window_maximized` | the main window itself | `app/frame.rs`, `paint.rs`; the window's place at each start | by reading |
| `url_history`, `folder_history`, `video_subs`, `song_covers`, `video_sounds` | remembered as used | Add URL, Download File Info, Download video | `settings::tests::history_keeps_each_entry_once_newest_first` |
| `phone_files`, `phone_files_last`, `phone_folders` | O → Remote → Phones | `app/phone_files.rs` | out of this audit (being changed) |
| `search.*` | Torrent search | `search.rs` | out of this audit (being changed) |
| `language_asked`, `helpers_asked`, `extension_never_ask`, `notes_seen`, `files_told`, `seven_zip_quiet`, `phone_card_shown`, `update_checked`, `minimize_default_off` | not settings: what DDM asked or showed once | their windows | `settings::tests::a_settings_file_from_2_0_reads_as_it_was_saved` |

### Properties of a download

`properties::Changes` (description, referrer, login, address, folder, "Download through"):
applied by `App::apply_properties` at once; a running download takes the login and referrer at
its next start, the address and "Through…" through its resume state (`follow_state`).

### The command line

`/d /p /f /a /n /s /exit /startup`, a `.torrent`, a magnet link, a Metalink file
(`mdm_ipc` parses them; `App::command_goes_on` acts). `/p` now holds with Download File Info
too (fixed). `/f` names the file; with the dialog showing, the address is still looked up for its
size and the rest, the name kept (fixed).

## Left as they are, on purpose

- **No proxy** used to give the system's proxy to every download while **Use the browser's
  proxy** was ticked (both defaults). Since 2.5 it is a direct connection, **Use system
  settings** is the default, and a list from before is carried over to it once
  (`Settings::keep_the_system_proxy`), so nobody behind a company's proxy is cut off.
- Torrent settings' network choices apply to the next torrent session (when none runs), as their
  window says.
