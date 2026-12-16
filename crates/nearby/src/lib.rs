mod discovery;
mod identity;
mod transport;

pub use identity::Identity;

use std::net::{Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use socket2::{Domain, Socket, Type};

const UNAVAILABLE: &str = "Nearby connections are unavailable. Check local network access.";
const HANDSHAKE_FAILED: &str = "Could not verify the nearby connection.";
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);
const IDLE_TIMEOUT: Duration = Duration::from_millis(200);

pub struct Server {
    listener: TcpListener,
    identity: Identity,
    discovery: discovery::Advertisement,
    accepting: bool,
}

impl Server {
    pub fn bind(identity: Identity, accepting: bool) -> Result<Self, String> {
        let listener = bind_listener().map_err(|_| UNAVAILABLE.to_owned())?;
        let port = listener
            .local_addr()
            .map_err(|_| UNAVAILABLE.to_owned())?
            .port();
        let discovery = discovery::Advertisement::new(&identity, port, accepting)?;
        Ok(Self {
            listener,
            identity,
            discovery,
            accepting,
        })
    }

    pub fn set_pairing(&mut self, enabled: bool) -> Result<(), String> {
        self.accepting = false;
        self.discovery.publish(enabled)?;
        self.accepting = enabled;
        Ok(())
    }

    pub fn accept(
        &mut self,
        invitation_code: Option<&str>,
        approved: &[String],
    ) -> Result<Option<Channel>, String> {
        let deadline = Instant::now() + IDLE_TIMEOUT;
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let code = invitation_code.filter(|code| self.accepting && valid_code(code));
                    let mut wire = transport::Wire::new(stream, HANDSHAKE_TIMEOUT)?;
                    let session = transport::respond(&mut wire, &self.identity, code, approved)?;
                    return Ok(Some(Channel { wire, session }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return Ok(None);
                    }
                    thread::sleep(remaining.min(Duration::from_millis(10)));
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(UNAVAILABLE.to_owned()),
            }
        }
    }
}

fn bind_listener() -> std::io::Result<TcpListener> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, None)?;
    socket.set_only_v6(false)?;
    socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)).into())?;
    socket.listen(16)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

impl Identity {
    pub fn join(&self, code: &str) -> Result<Channel, String> {
        if !valid_code(code) {
            return Err("Enter the six-digit invitation code.".to_owned());
        }
        self.dial(None, Some(code))
    }

    pub fn connect(&self, known_peer: &str) -> Result<Channel, String> {
        let peer = identity::parse_id(known_peer)
            .filter(|peer| peer != &self.public)
            .ok_or_else(|| HANDSHAKE_FAILED.to_owned())?;
        self.dial(Some(peer), None)
    }

    fn dial(&self, pinned: Option<[u8; 32]>, code: Option<&str>) -> Result<Channel, String> {
        let target = discovery::find(self, pinned)?;
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        for address in target.addresses {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            if let Ok(stream) =
                TcpStream::connect_timeout(&address, remaining.min(Duration::from_millis(400)))
            {
                let mut wire = transport::Wire::new(stream, HANDSHAKE_TIMEOUT)?;
                let session = transport::initiate(&mut wire, self, &target.peer, code)?;
                return Ok(Channel { wire, session });
            }
        }
        Err("Could not reach the nearby computer.".to_owned())
    }
}

fn valid_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit())
}

pub struct Channel {
    wire: transport::Wire,
    session: transport::Session,
}

impl Channel {
    pub fn peer_id(&self) -> String {
        hex::encode(self.session.peer)
    }

    pub fn is_pairing(&self) -> bool {
        self.session.pairing
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.wire.set_deadline(Duration::from_secs(15));
        let result = self.session.send(&mut self.wire, bytes);
        if result.is_err() {
            self.wire.close();
        }
        result
    }

    pub fn recv(&mut self, timeout: Duration) -> Result<Vec<u8>, String> {
        self.wire.set_deadline(timeout);
        let result = self.session.recv(&mut self.wire);
        if result.is_err() {
            self.wire.close();
        }
        result
    }
}
