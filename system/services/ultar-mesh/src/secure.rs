//! The encrypted channel between two devices: Noise XX (X25519, ChaCha20-Poly1305,
//! BLAKE2s) over one TCP connection. Both sides prove their static key; one Noise message
//! carries one frame, prefixed with its length.

use crate::wire::{self, Frame};
use snow::{Builder, StatelessTransportState};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const MAX_MESSAGE: usize = 65_535;
/// The whole handshake takes no longer (through the relay: each of its messages).
const HANDSHAKE_TIME: Duration = Duration::from_secs(10);

/// Why a channel failed.
#[derive(Debug)]
pub enum ChannelError {
    /// The connection.
    Io(std::io::Error),
    /// The other side did not follow the protocol, or the keys are wrong.
    Protocol,
    /// A channel to that device stands already ([`open_new`]).
    Linked,
}

impl From<std::io::Error> for ChannelError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<snow::Error> for ChannelError {
    fn from(_: snow::Error) -> Self {
        Self::Protocol
    }
}

/// This device's static key pair.
#[derive(Clone)]
pub struct Keys {
    /// The private half (never leaves the device).
    pub private: Vec<u8>,
    /// The public half (the device id is derived from it).
    pub public: Vec<u8>,
}

impl Keys {
    /// A fresh pair.
    pub fn generate() -> Option<Self> {
        let pair = Builder::new(PATTERN.parse().ok()?)
            .generate_keypair()
            .ok()?;
        Some(Self {
            private: pair.private,
            public: pair.public,
        })
    }
}

/// The sending half of a connection that carries whole messages.
pub trait Tx: Send {
    /// Sends one message.
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()>;
    /// Closes the connection.
    fn close(&mut self);
}

/// The receiving half of a connection that carries whole messages.
pub trait Rx: Send {
    /// Waits for the next message.
    fn recv(&mut self) -> std::io::Result<Vec<u8>>;
    /// How long [`Rx::recv`] waits (`None`: for ever).
    fn limit(&mut self, time: Option<Duration>);
}

struct Tcp {
    stream: TcpStream,
    /// Until when everything that is waited for has to be there.
    until: Option<Instant>,
}

impl Tcp {
    fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            until: None,
        }
    }

    /// Fills `bytes` in time: who sends one now and then gets no more of it for that.
    fn fill(&mut self, bytes: &mut [u8]) -> std::io::Result<()> {
        let Some(until) = self.until else {
            return self.stream.read_exact(bytes);
        };
        let mut got = 0;
        while got < bytes.len() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
            match self.stream.read(&mut bytes[got..]) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => got += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

impl Tx for Tcp {
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let len = u16::try_from(bytes.len()).map_err(|_| ErrorKind::InvalidInput)?;
        let head = self.stream.write_all(&len.to_be_bytes());
        let sent = head.and_then(|()| self.stream.write_all(bytes));
        if sent.is_err() {
            // part of the message may be out: nothing behind it could be read any more
            self.close();
        }
        sent
    }

    fn close(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

impl Rx for Tcp {
    fn recv(&mut self) -> std::io::Result<Vec<u8>> {
        let mut len = [0u8; 2];
        self.fill(&mut len)?;
        let mut bytes = vec![0u8; usize::from(u16::from_be_bytes(len))];
        self.fill(&mut bytes)?;
        Ok(bytes)
    }

    fn limit(&mut self, time: Option<Duration>) {
        self.until = time.map(|time| Instant::now() + time);
        let _ = self.stream.set_read_timeout(time);
    }
}

/// The sending half of a channel (shared between threads).
#[derive(Clone)]
pub struct Sender {
    state: Arc<StatelessTransportState>,
    stream: Arc<Mutex<(Box<dyn Tx>, u64)>>,
}

impl Sender {
    /// Sends one frame; `false` when it does not fit or the connection is gone.
    pub fn send(&self, frame: &Frame) -> bool {
        let Some(plain) = wire::pack(frame) else {
            return false;
        };
        let Ok(mut guard) = self.stream.lock() else {
            return false;
        };
        let mut cipher = vec![0u8; plain.len() + 16];
        let nonce = guard.1;
        let Ok(n) = self.state.write_message(nonce, &plain, &mut cipher) else {
            return false;
        };
        guard.1 += 1;
        guard.0.send(&cipher[..n]).is_ok()
    }

    /// Closes the connection (the receiving half ends too).
    pub fn close(&self) {
        if let Ok(mut guard) = self.stream.lock() {
            guard.0.close();
        }
    }
}

/// The receiving half of a channel.
pub struct Receiver {
    state: Arc<StatelessTransportState>,
    stream: Box<dyn Rx>,
    nonce: AtomicU64,
    size: usize,
}

impl Receiver {
    /// Bytes of the frame received last.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Waits for the next frame; `None` when the connection ended or was tampered with.
    pub fn receive(&mut self) -> Option<Frame> {
        let cipher = self.stream.recv().ok()?;
        self.size = cipher.len();
        let mut plain = vec![0u8; cipher.len()];
        let nonce = self.nonce.fetch_add(1, Ordering::SeqCst);
        let n = self.state.read_message(nonce, &cipher, &mut plain).ok()?;
        wire::unpack(&plain[..n])
    }
}

/// An open channel and the static key the other side proved.
pub struct Channel {
    /// Send frames.
    pub sender: Sender,
    /// Receive frames.
    pub receiver: Receiver,
    /// The other side's static public key.
    pub remote: Vec<u8>,
    /// The handshake hash: the same at both ends, new for every channel, known to nobody else.
    /// The device key signs it to show that this very channel is its own (OFFEN-PLAN 6.3b).
    pub hash: [u8; 32],
}

/// Asked about the key of the device a connection reached: `true` when a channel to it stands
/// already.
pub type Linked<'a> = &'a dyn Fn(&[u8]) -> bool;

/// Runs the handshake on a TCP connection (`initiator`: this side connected).
pub fn open(stream: TcpStream, keys: &Keys, initiator: bool) -> Result<Channel, ChannelError> {
    open_new(stream, keys, initiator, &|_| false)
}

/// Like [`open`]; a connection of this side to a device that is `linked` ends before that
/// device learns who called: its standing channel stays, with all that runs over it.
pub fn open_new(
    stream: TcpStream,
    keys: &Keys,
    initiator: bool,
    linked: Linked<'_>,
) -> Result<Channel, ChannelError> {
    stream.set_nodelay(true)?;
    let writer = stream.try_clone()?;
    let (tx, rx) = (Box::new(Tcp::new(writer)), Box::new(Tcp::new(stream)));
    open_on(tx, rx, keys, initiator, linked)
}

/// Runs the handshake on any connection that carries whole messages ([`open_new`]).
pub fn open_on(
    mut tx: Box<dyn Tx>,
    mut rx: Box<dyn Rx>,
    keys: &Keys,
    initiator: bool,
    linked: Linked<'_>,
) -> Result<Channel, ChannelError> {
    rx.limit(Some(HANDSHAKE_TIME));
    let builder = Builder::new(PATTERN.parse()?).local_private_key(&keys.private)?;
    let mut noise = if initiator {
        builder.build_initiator()?
    } else {
        builder.build_responder()?
    };
    let mut buffer = vec![0u8; MAX_MESSAGE];
    let mut mine = initiator;
    while !noise.is_handshake_finished() {
        if mine {
            // the other side proved its key and does not know this one yet
            if initiator && noise.get_remote_static().is_some_and(linked) {
                tx.close();
                return Err(ChannelError::Linked);
            }
            let n = noise.write_message(&[], &mut buffer)?;
            tx.send(&buffer[..n])?;
        } else {
            let message = rx.recv()?;
            noise.read_message(&message, &mut buffer)?;
        }
        mine = !mine;
    }
    let remote = noise
        .get_remote_static()
        .ok_or(ChannelError::Protocol)?
        .to_vec();
    let hash =
        <[u8; 32]>::try_from(noise.get_handshake_hash()).map_err(|_| ChannelError::Protocol)?;
    let state = Arc::new(noise.into_stateless_transport_mode()?);
    rx.limit(None);
    Ok(Channel {
        sender: Sender {
            state: state.clone(),
            stream: Arc::new(Mutex::new((tx, 0))),
        },
        receiver: Receiver {
            state,
            stream: rx,
            nonce: AtomicU64::new(0),
            size: 0,
        },
        remote,
        hash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn pair() -> (Channel, Channel, Keys, Keys) {
        let (a, b) = (Keys::generate().unwrap(), Keys::generate().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let kb = b.clone();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            open(stream, &kb, false).unwrap()
        });
        let client = open(TcpStream::connect(addr).unwrap(), &a, true).unwrap();
        (client, server.join().unwrap(), a, b)
    }

    #[test]
    fn both_ends_share_a_handshake_hash_that_differs_per_channel() {
        let (a, b, _, _) = pair();
        let (c, d, _, _) = pair();
        assert_eq!(a.hash, b.hash);
        assert_eq!(c.hash, d.hash);
        assert_ne!(a.hash, c.hash, "a new channel, a new hash");
    }

    #[test]
    fn both_sides_prove_their_key_and_frames_arrive_in_order() {
        let (mut client, mut server, a, b) = pair();
        assert_eq!(client.remote, b.public);
        assert_eq!(server.remote, a.public);
        for seq in 0..50 {
            assert!(client.sender.send(&Frame::Clip {
                seq,
                text: "x".repeat(1000),
            }));
        }
        for seq in 0..50 {
            match server.receiver.receive() {
                Some(Frame::Clip { seq: got, .. }) => assert_eq!(got, seq),
                other => panic!("{other:?}"),
            }
        }
        assert!(server.sender.send(&Frame::PairRefused));
        assert_eq!(client.receiver.receive(), Some(Frame::PairRefused));
    }

    #[test]
    fn a_closed_channel_ends_the_other_side() {
        let (client, mut server, _, _) = pair();
        client.sender.close();
        assert_eq!(server.receiver.receive(), None);
        assert!(!client.sender.send(&Frame::PairRefused));
    }

    /// A byte now and then kept a connection, and with it a thread, for days.
    #[test]
    fn who_sends_byte_by_byte_gets_no_more_time() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut rx = Tcp::new(listener.accept().unwrap().0);
        std::thread::spawn(move || {
            slow.write_all(&[0, 200]).unwrap();
            while slow.write_all(&[7]).is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let begin = Instant::now();
        rx.limit(Some(Duration::from_millis(400)));
        assert!(rx.recv().is_err());
        assert!(begin.elapsed() < Duration::from_secs(3), "still waiting");
    }

    /// A device that is gone, or takes nothing any more, in the middle of a call: the thread that
    /// serves the others as well goes on, and the channel is over at both ends.
    #[test]
    fn who_takes_nothing_any_more_loses_the_channel() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut there, _) = listener.accept().unwrap();
        let (soon, late) = (Duration::from_millis(300), Duration::from_secs(5));
        stream.set_write_timeout(Some(soon)).unwrap();
        there.set_read_timeout(Some(late)).unwrap();
        let mut tx = Tcp::new(stream);
        let begin = Instant::now();
        while tx.send(&[7; 60_000]).is_ok() {
            assert!(begin.elapsed() < Duration::from_secs(20), "it waits on");
        }
        assert!(
            tx.send(b"more").is_err(),
            "nothing goes behind half a message"
        );
        // the other end reads what was sent, and then the end
        assert!(std::io::copy(&mut there, &mut std::io::sink()).is_ok());
    }

    #[test]
    fn plain_bytes_are_refused() {
        let b = Keys::generate().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            open(stream, &b, false).is_err()
        });
        let mut raw = TcpStream::connect(addr).unwrap();
        raw.write_all(&[0, 4, 1, 2, 3, 4]).unwrap();
        assert!(server.join().unwrap());
    }
}
