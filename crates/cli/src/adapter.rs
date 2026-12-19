//! The network adapter a command's connections go through: the one `--adapter` names, else the
//! one chosen in the app's Options. People choose one to keep DDM inside their VPN, so no
//! command goes around it: while it isn't connected, the command stops and says so.

use mdm_engine::Route;

use super::*;

/// How a command's connections leave this computer. The helpers it runs are held to it too.
pub(super) fn hold(app: Option<&dyn FromApp>, adapter: Option<&str>) -> anyhow::Result<Route> {
    let route = match adapter {
        // Worked out once, as the app does each second (a missing adapter: Down).
        Some(a) => mdm_engine::net::route_for(a, &mdm_engine::net::adapters()),
        None => app.map(|a| a.route()).unwrap_or_default(),
    };
    if let Route::Down { label } = &route {
        anyhow::bail!("the network adapter {label} is not connected: nothing was sent");
    }
    mdm_tools::proc::set_route(route.clone());
    Ok(route)
}
