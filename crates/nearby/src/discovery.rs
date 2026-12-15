use std::collections::{BTreeSet, HashMap};
use std::net::{SocketAddr, SocketAddrV6};
use std::thread;
use std::time::{Duration, Instant};

use mdns_sd::{Error, ResolvedService, ScopedIp, ServiceDaemon, ServiceEvent, ServiceInfo};

use crate::{identity::parse_id, Identity, UNAVAILABLE};

const SERVICE_TYPE: &str = "_sops-nearby._tcp.local.";
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);

struct Daemon(ServiceDaemon);

impl Daemon {
    fn new() -> Result<Self, String> {
        ServiceDaemon::new()
            .map(Self)
            .map_err(|_| UNAVAILABLE.to_owned())
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let deadline = Instant::now() + Duration::from_millis(200);
        loop {
            match self.0.shutdown() {
                Ok(done) => {
                    let _ = done.recv_deadline(deadline);
                    break;
                }
                Err(Error::Again) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    }
}

pub(crate) struct Advertisement {
    daemon: Daemon,
    id: String,
    fullname: String,
    port: u16,
}

impl Advertisement {
    pub(crate) fn new(identity: &Identity, port: u16, accepting: bool) -> Result<Self, String> {
        let id = identity.public_id();
        let fullname = format!("{}.{}", &id[..32], SERVICE_TYPE);
        let result = Self {
            daemon: Daemon::new()?,
            id,
            fullname,
            port,
        };
        result.publish(accepting)?;
        Ok(result)
    }

    pub(crate) fn publish(&self, accepting: bool) -> Result<(), String> {
        let instance = &self.id[..32];
        let properties = [
            ("id", self.id.as_str()),
            ("invite", if accepting { "1" } else { "0" }),
        ];
        let info = ServiceInfo::new(
            SERVICE_TYPE,
            instance,
            &format!("sops-{instance}.local."),
            "",
            self.port,
            &properties[..],
        )
        .map_err(|_| UNAVAILABLE.to_owned())?
        .enable_addr_auto();
        self.daemon
            .0
            .register(info)
            .map_err(|_| UNAVAILABLE.to_owned())
    }
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        if let Ok(done) = self.daemon.0.unregister(&self.fullname) {
            let _ = done.recv_timeout(Duration::from_millis(200));
        }
    }
}

pub(crate) struct Target {
    pub(crate) peer: [u8; 32],
    pub(crate) addresses: BTreeSet<SocketAddr>,
}

pub(crate) fn find(identity: &Identity, pinned: Option<[u8; 32]>) -> Result<Target, String> {
    let daemon = Daemon::new()?;
    let events = daemon
        .0
        .browse(SERVICE_TYPE)
        .map_err(|_| UNAVAILABLE.to_owned())?;
    let deadline = Instant::now() + DISCOVERY_TIMEOUT;
    let mut invitations = HashMap::new();
    loop {
        match events.recv_deadline(deadline) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                if let Some(target) = target(&info, &identity.public, pinned) {
                    if pinned.is_some() {
                        return Ok(target);
                    }
                    invitations.insert(info.get_fullname().to_owned(), target);
                } else {
                    invitations.remove(info.get_fullname());
                }
            }
            Ok(ServiceEvent::ServiceRemoved(_, name)) => {
                invitations.remove(&name);
            }
            Ok(_) => {}
            Err(_) => break,
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    let mut targets = invitations.into_values();
    let mut first = targets
        .next()
        .ok_or_else(|| "No nearby computer was found.".to_owned())?;
    for other in targets {
        if other.peer != first.peer {
            return Err("More than one invitation is active nearby.".to_owned());
        }
        first.addresses.extend(other.addresses);
    }
    Ok(first)
}

fn target(info: &ResolvedService, own: &[u8; 32], pinned: Option<[u8; 32]>) -> Option<Target> {
    let peer = parse_id(info.get_property_val_str("id")?)?;
    if &peer == own || info.get_port() == 0 {
        return None;
    }
    match pinned {
        Some(expected) if peer == expected => {}
        None if info.get_property_val_str("invite") == Some("1") => {}
        _ => return None,
    }
    let addresses: BTreeSet<_> = info
        .get_addresses()
        .iter()
        .filter_map(|ip| match ip {
            ScopedIp::V4(ip) if ip.addr().is_private() || ip.addr().is_link_local() => {
                Some(SocketAddr::from((*ip.addr(), info.get_port())))
            }
            ScopedIp::V6(ip) if ip.addr().is_unicast_link_local() && ip.scope_id().index != 0 => {
                Some(SocketAddrV6::new(*ip.addr(), info.get_port(), 0, ip.scope_id().index).into())
            }
            ScopedIp::V6(ip) if ip.addr().is_unique_local() => {
                Some(SocketAddr::from((*ip.addr(), info.get_port())))
            }
            _ => None,
        })
        .collect();
    (!addresses.is_empty()).then_some(Target { peer, addresses })
}
