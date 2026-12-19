//! The resolver behind each of a download's clients: its fixed addresses, its DNS, its way out and
//! its address family, the address that answers first in front.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use super::{
    DnsChoice, DnsError, DnsResolver, ask, build, local_name, race, reachable, reachable_first,
};
use crate::family::Family;
use crate::net::Route;
use crate::networks::Link;

pub(crate) struct Resolver {
    /// Fixed addresses for host names, like hosts-file entries (`Options::hosts`).
    hosts: HashMap<String, Vec<IpAddr>>,
    /// The port the race connects to: the download's (redirects usually keep the scheme).
    port: u16,
    /// The chosen DNS, and its resolver once the first lookup made it (shared by the client's
    /// connections, so its cache serves all of them).
    dns: Arc<Chosen>,
}

struct Chosen {
    choice: DnsChoice,
    extra_roots: Vec<Vec<u8>>,
    /// The network adapter connections go through (#35): the DNS is asked through it, the race
    /// connects through it, and only addresses it can reach are handed on.
    route: Route,
    /// The network the download's first request goes over, of several (`crate::networks`): names
    /// are asked as its other connections ask them.
    link: Option<Arc<Link>>,
    /// Only IPv4's or IPv6's addresses (`crate::family`).
    family: Option<Family>,
    resolver: tokio::sync::OnceCell<Result<DnsResolver, DnsError>>,
}

impl Chosen {
    /// `host`'s addresses (`fixed`: those given for it) that the way out can reach.
    async fn look_up(
        &self,
        host: &str,
        port: u16,
        fixed: Option<Vec<IpAddr>>,
    ) -> Result<Vec<IpAddr>, Box<dyn std::error::Error + Send + Sync>> {
        if let Route::Down { label } = &self.route {
            return Err(Box::new(DnsError::from(crate::net::NetError::Down {
                label: label.clone(),
            })));
        }
        let ips: Vec<IpAddr> = match fixed {
            Some(ips) => ips,
            None if let Some(link) = &self.link => {
                link.look_up(&self.choice, host, port, &self.extra_roots, &self.route)
                    .await?
            }
            None if self.choice.is_system() || local_name(host) => {
                tokio::net::lookup_host((host, port))
                    .await?
                    .map(|a| a.ip())
                    .collect()
            }
            None => {
                let resolver = self
                    .resolver
                    .get_or_init(|| build(&self.choice, &self.extra_roots, &self.route))
                    .await
                    .as_ref()
                    .map_err(|e| e.clone())?;
                ask(resolver, &self.choice, host, port).await?
            }
        };
        // An address of the family the adapter lacks would be connected unbound (#35).
        Ok(reachable(ips, &self.route)?)
    }
}

impl Resolver {
    pub(crate) fn new(
        hosts: &[(String, Vec<IpAddr>)],
        port: u16,
        dns: &DnsChoice,
        extra_roots: &[Vec<u8>],
        route: &Route,
    ) -> Self {
        Resolver {
            hosts: hosts
                .iter()
                .map(|(h, ips)| (h.to_ascii_lowercase(), ips.clone()))
                .collect(),
            port,
            dns: Arc::new(Chosen {
                choice: dns.clone(),
                extra_roots: extra_roots.to_vec(),
                route: route.clone(),
                link: None,
                family: None,
                resolver: tokio::sync::OnceCell::new(),
            }),
        }
    }

    /// A download's: its fixed addresses, its DNS, its way out (`route`, which a connection may
    /// have of its own) and its address family.
    pub(crate) fn of(opts: &crate::Options, port: u16, route: &Route) -> Self {
        let mut r = Self::new(&opts.hosts, port, &opts.dns, &opts.extra_roots, route);
        if let Some(dns) = Arc::get_mut(&mut r.dns) {
            dns.link = opts.link.clone();
            dns.family = opts.family;
        }
        r
    }

    /// The family other than `than`'s, when `host` has an address of it that answers.
    pub(crate) async fn other_family(&self, host: &str, than: Family) -> Option<Family> {
        let other = than.other();
        let fixed = self.hosts.get(&host.to_ascii_lowercase()).cloned();
        let ips = self.dns.look_up(host, self.port, fixed).await.ok()?;
        let of_other: Vec<IpAddr> = ips
            .into_iter()
            .filter(|ip| Family::of(*ip) == other)
            .collect();
        race(&of_other, self.port, &self.dns.route).await?;
        Some(other)
    }
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_ascii_lowercase();
        let fixed = self.hosts.get(&host).cloned();
        let port = self.port;
        let dns = self.dns.clone();
        Box::pin(async move {
            // Its time is left out of the connection's (#140, `server::dns_spent`).
            let started = std::time::Instant::now();
            let found: Result<Addrs, Box<dyn std::error::Error + Send + Sync>> = async {
                let ips = dns.look_up(&host, port, fixed).await?;
                let ips = match dns.family {
                    Some(f) => f.among(ips),
                    None => ips,
                };
                let ips = reachable_first(&host, ips, port, &dns.route).await;
                // Port 0: reqwest then uses the URL's port (a non-zero port here would win).
                let addrs: Addrs = Box::new(ips.into_iter().map(|ip| SocketAddr::new(ip, 0)));
                Ok(addrs)
            }
            .await;
            crate::server::dns_spent(started.elapsed());
            found
        })
    }
}
