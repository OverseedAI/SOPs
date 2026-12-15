use super::{initiate, respond, Identity, Session, CHUNK_BYTES, MAX_FRAME};
use std::io::{self, Cursor, Read, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use zeroize::Zeroizing;

struct MemoryWire {
    tx: Sender<Vec<u8>>,
    rx: Receiver<Vec<u8>>,
    pending: Cursor<Vec<u8>>,
}

impl Read for MemoryWire {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let available = self.pending.read(bytes)?;
        if available != 0 {
            return Ok(available);
        }
        if let Ok(message) = self.rx.recv_timeout(Duration::from_secs(1)) {
            self.pending = Cursor::new(message);
            return self.pending.read(bytes);
        }
        Ok(0)
    }
}

impl Write for MemoryWire {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.tx
            .send(bytes.to_vec())
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn exchange(
    entered: Option<&str>,
    offered: Option<&str>,
    pin_server: bool,
    approve_client: bool,
) -> (Result<Session, String>, Result<Session, String>) {
    let client = Identity::from_secret(Zeroizing::new(vec![23; 32])).unwrap();
    let server = Identity::from_secret(Zeroizing::new(vec![42; 32])).unwrap();
    let expected = if pin_server { server.public } else { [2; 32] };
    let approved = if approve_client {
        vec![client.public_id()]
    } else {
        Vec::new()
    };
    let (client_tx, server_rx) = channel();
    let (server_tx, client_rx) = channel();
    let mut left = MemoryWire {
        tx: client_tx,
        rx: client_rx,
        pending: Cursor::default(),
    };
    let mut right = MemoryWire {
        tx: server_tx,
        rx: server_rx,
        pending: Cursor::default(),
    };
    std::thread::scope(|scope| {
        let responder = scope.spawn(move || respond(&mut right, &server, offered, &approved));
        let initiated = initiate(&mut left, &client, &expected, entered);
        drop(left);
        (initiated, responder.join().unwrap())
    })
}

#[test]
fn pairing_transfers_a_frame_across_noise_records() {
    let (left, right) = exchange(Some("012345"), Some("012345"), true, false);
    let mut left = left.unwrap();
    let mut right = right.unwrap();
    assert!(left.pairing && right.pairing);
    let message = vec![42; CHUNK_BYTES + 1];
    let mut stream = Vec::new();
    left.send(&mut stream, &message).unwrap();
    assert_eq!(right.recv(&mut Cursor::new(stream)).unwrap(), message);
}

#[test]
fn incorrect_code_fails_on_both_peers() {
    let (left, right) = exchange(Some("112345"), Some("012345"), true, false);
    assert!(left.is_err() && right.is_err());
}

#[test]
fn disabled_pairing_rejects_an_approved_peer_using_a_code() {
    let (left, right) = exchange(Some("012345"), None, true, true);
    assert!(left.is_err() && right.is_err());
}

#[test]
fn reconnect_requires_the_initiator_pin() {
    let (left, right) = exchange(None, None, false, true);
    assert!(left.is_err() && right.is_err());
}

#[test]
fn reconnect_requires_responder_approval() {
    let (left, right) = exchange(None, None, true, false);
    assert!(left.is_err() && right.is_err());
}

#[test]
fn reconnect_authenticates_a_bounded_frame_header() {
    let (left, right) = exchange(None, None, true, true);
    let mut left = left.unwrap();
    let mut right = right.unwrap();
    assert!(!left.pairing && !right.pairing);
    let mut stream = Vec::new();
    let length = ((MAX_FRAME + 1) as u32).to_be_bytes();
    let mut oversized = [0; 20];
    left.noise.write_message(&length, &mut oversized).unwrap();
    assert!(right.recv(&mut Cursor::new(oversized)).is_err());
    left.send(&mut stream, b"").unwrap();
    stream[0] ^= 1;
    assert!(right.recv(&mut Cursor::new(stream)).is_err());
}
