use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

use curve25519_dalek::{edwards::CompressedEdwardsY, traits::IsIdentity};
use snow::{Builder, HandshakeState, TransportState};
use spake2::{Ed25519Group, Identity as PakeIdentity, Password, Spake2};
use zeroize::Zeroizing;

use crate::{
    identity::{parse_id, valid_public_key, NOISE_XX},
    Identity, HANDSHAKE_FAILED,
};

const NOISE_PAIRING: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
const MAX_FRAME: usize = 8 * 1024 * 1024;
const TAG_BYTES: usize = 16;
const CHUNK_BYTES: usize = u16::MAX as usize - TAG_BYTES;
const FRAME_FAILED: &str = "Could not verify the nearby message.";
const CONNECTION_CLOSED: &str = "The nearby connection closed.";

#[repr(u8)]
#[derive(Clone, Copy)]
enum Mode {
    Reconnect = 1,
    Pairing = 2,
}

pub(crate) struct Wire {
    stream: TcpStream,
    deadline: Instant,
    closed: bool,
}

impl Wire {
    pub(crate) fn new(stream: TcpStream, timeout: Duration) -> Result<Self, String> {
        stream
            .set_nonblocking(false)
            .map_err(|_| CONNECTION_CLOSED.to_owned())?;
        stream
            .set_nodelay(true)
            .map_err(|_| CONNECTION_CLOSED.to_owned())?;
        let mut wire = Self {
            stream,
            deadline: Instant::now(),
            closed: false,
        };
        wire.set_deadline(timeout);
        Ok(wire)
    }

    pub(crate) fn set_deadline(&mut self, timeout: Duration) {
        self.deadline = Instant::now() + timeout.min(Duration::from_secs(24 * 60 * 60));
    }

    fn remaining(&self) -> io::Result<Duration> {
        if self.closed {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(remaining)
    }

    pub(crate) fn close(&mut self) {
        self.closed = true;
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Read for Wire {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(self.remaining()?))?;
        self.stream.read(buffer)
    }
}

impl Write for Wire {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(Some(self.remaining()?))?;
        self.stream.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn failed(_: impl std::fmt::Debug) -> String {
    HANDSHAKE_FAILED.to_owned()
}

fn frame_failed(_: snow::Error) -> String {
    FRAME_FAILED.to_owned()
}

fn io_failed(error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "The nearby connection timed out.",
        _ => CONNECTION_CLOSED,
    }
    .to_owned()
}

fn pake(
    wire: &mut (impl Read + Write),
    code: &str,
    server: &[u8; 32],
    initiator: bool,
) -> Result<Zeroizing<[u8; 32]>, String> {
    let password = Password::new(code.as_bytes());
    let client_id = PakeIdentity::new(b"sops-nearby-v1/initiator");
    let mut server_id = b"sops-nearby-v1/responder/".to_vec();
    server_id.extend_from_slice(server);
    let server_id = PakeIdentity::new(&server_id);
    let (exchange, outbound) = if initiator {
        Spake2::<Ed25519Group>::start_a(&password, &client_id, &server_id)
    } else {
        Spake2::<Ed25519Group>::start_b(&password, &client_id, &server_id)
    };
    let mut inbound = [0; 33];
    wire.write_all(&outbound).map_err(failed)?;
    wire.read_exact(&mut inbound).map_err(failed)?;
    let encoded_point: [u8; 32] = inbound[1..].try_into().map_err(failed)?;
    let point = CompressedEdwardsY(encoded_point)
        .decompress()
        .filter(|point| point.is_torsion_free() && !point.is_identity())
        .ok_or_else(|| HANDSHAKE_FAILED.to_owned())?;
    if point.compress().to_bytes() != encoded_point {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    let shared = Zeroizing::new(exchange.finish(&inbound).map_err(failed)?);
    let mut key = Zeroizing::new([0; 32]);
    if key.len() != shared.len() {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    key.copy_from_slice(&shared);
    Ok(key)
}

fn noise(
    identity: &Identity,
    psk: Option<&[u8; 32]>,
    initiator: bool,
) -> Result<HandshakeState, String> {
    let name = if psk.is_some() {
        NOISE_PAIRING
    } else {
        NOISE_XX
    };
    let mut builder = Builder::new(name.parse().map_err(failed)?)
        .local_private_key(&identity.private)
        .map_err(failed)?
        .prologue(b"sops-nearby-v1")
        .map_err(failed)?;
    if let Some(psk) = psk {
        builder = builder.psk(3, psk).map_err(failed)?;
    }
    if initiator {
        builder.build_initiator().map_err(failed)
    } else {
        builder.build_responder().map_err(failed)
    }
}

fn write_handshake<const LEN: usize>(
    wire: &mut impl Write,
    noise: &mut HandshakeState,
) -> Result<(), String> {
    let mut message = [0; LEN];
    let size = noise.write_message(&[], &mut message).map_err(failed)?;
    if size != LEN {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    wire.write_all(&message).map_err(failed)
}

fn read_handshake<const LEN: usize>(
    wire: &mut impl Read,
    noise: &mut HandshakeState,
    has_ephemeral: bool,
) -> Result<(), String> {
    let mut message = [0; LEN];
    wire.read_exact(&mut message).map_err(failed)?;
    if has_ephemeral && !valid_public_key(message[..32].try_into().map_err(failed)?) {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    noise.read_message(&message, &mut []).map_err(failed)?;
    Ok(())
}

pub(crate) fn initiate(
    wire: &mut (impl Read + Write),
    identity: &Identity,
    expected: &[u8; 32],
    code: Option<&str>,
) -> Result<Session, String> {
    let mode = if code.is_some() {
        Mode::Pairing
    } else {
        Mode::Reconnect
    };
    wire.write_all(&[mode as u8]).map_err(failed)?;
    let psk = code
        .map(|code| pake(wire, code, expected, true))
        .transpose()?;
    let mut noise = noise(identity, psk.as_deref(), true)?;
    if psk.is_some() {
        write_handshake::<48>(wire, &mut noise)?;
    } else {
        write_handshake::<32>(wire, &mut noise)?;
    }
    read_handshake::<96>(wire, &mut noise, true)?;
    if !valid_public_key(expected) || noise.get_remote_static() != Some(expected.as_slice()) {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    write_handshake::<64>(wire, &mut noise)?;
    let mut session = Session::new(noise, *expected, code.is_some())?;
    let mut confirmation = [0; TAG_BYTES + 1];
    wire.read_exact(&mut confirmation).map_err(failed)?;
    let mut plaintext = [0];
    let length = session
        .noise
        .read_message(&confirmation, &mut plaintext)
        .map_err(failed)?;
    if length != 1 || plaintext != [1] {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    Ok(session)
}

pub(crate) fn respond(
    wire: &mut (impl Read + Write),
    identity: &Identity,
    code: Option<&str>,
    approved: &[String],
) -> Result<Session, String> {
    let mut mode = [0];
    wire.read_exact(&mut mode).map_err(failed)?;
    let psk = match mode[0] {
        1 => None,
        2 => {
            let code = code.ok_or_else(|| HANDSHAKE_FAILED.to_owned())?;
            Some(pake(wire, code, &identity.public, false)?)
        }
        _ => return Err(HANDSHAKE_FAILED.to_owned()),
    };
    let mut noise = noise(identity, psk.as_deref(), false)?;
    if psk.is_some() {
        read_handshake::<48>(wire, &mut noise, true)?;
    } else {
        read_handshake::<32>(wire, &mut noise, true)?;
    }
    write_handshake::<96>(wire, &mut noise)?;
    read_handshake::<64>(wire, &mut noise, false)?;
    let peer: [u8; 32] = noise
        .get_remote_static()
        .and_then(|key| key.try_into().ok())
        .ok_or_else(|| HANDSHAKE_FAILED.to_owned())?;
    if !valid_public_key(&peer)
        || peer == identity.public
        || (psk.is_none() && !approved.iter().any(|id| parse_id(id) == Some(peer)))
    {
        return Err(HANDSHAKE_FAILED.to_owned());
    }
    let mut session = Session::new(noise, peer, psk.is_some())?;
    let mut confirmation = [0; TAG_BYTES + 1];
    let length = session
        .noise
        .write_message(&[1], &mut confirmation)
        .map_err(failed)?;
    wire.write_all(&confirmation[..length]).map_err(failed)?;
    Ok(session)
}

pub(crate) struct Session {
    noise: TransportState,
    pub(crate) peer: [u8; 32],
    pub(crate) pairing: bool,
}

impl Session {
    fn new(noise: HandshakeState, peer: [u8; 32], pairing: bool) -> Result<Self, String> {
        Ok(Self {
            noise: noise.into_transport_mode().map_err(failed)?,
            peer,
            pairing,
        })
    }

    pub(crate) fn send(&mut self, wire: &mut impl Write, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > MAX_FRAME {
            return Err("The nearby message is too large.".to_owned());
        }
        let mut header = [0; 4 + TAG_BYTES];
        let size = self
            .noise
            .write_message(&(bytes.len() as u32).to_be_bytes(), &mut header)
            .map_err(frame_failed)?;
        wire.write_all(&header[..size]).map_err(io_failed)?;
        let mut ciphertext = vec![0; bytes.len().min(CHUNK_BYTES) + TAG_BYTES];
        for chunk in bytes.chunks(CHUNK_BYTES) {
            let size = self
                .noise
                .write_message(chunk, &mut ciphertext)
                .map_err(frame_failed)?;
            wire.write_all(&ciphertext[..size]).map_err(io_failed)?;
        }
        Ok(())
    }

    pub(crate) fn recv(&mut self, wire: &mut impl Read) -> Result<Vec<u8>, String> {
        let mut header = [0; 4 + TAG_BYTES];
        wire.read_exact(&mut header).map_err(io_failed)?;
        let mut length = [0; 4];
        self.noise
            .read_message(&header, &mut length)
            .map_err(frame_failed)?;
        let length = u32::from_be_bytes(length) as usize;
        if length > MAX_FRAME {
            return Err(FRAME_FAILED.to_owned());
        }
        let mut plaintext = vec![0; length];
        let mut ciphertext = vec![0; length.min(CHUNK_BYTES) + TAG_BYTES];
        for chunk in plaintext.chunks_mut(CHUNK_BYTES) {
            let record = &mut ciphertext[..chunk.len() + TAG_BYTES];
            wire.read_exact(record).map_err(io_failed)?;
            self.noise
                .read_message(record, chunk)
                .map_err(frame_failed)?;
        }
        Ok(plaintext)
    }
}

#[cfg(test)]
mod tests;
