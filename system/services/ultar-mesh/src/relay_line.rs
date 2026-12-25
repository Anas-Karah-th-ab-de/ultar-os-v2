//! The line to the relay: every step of connecting has an end, and a line that died without a word
//! is noticed. The relay ends a connection it hears nothing from for 90 s (`relais` in
//! `server/ultraos-server/src/verbund.rs`), so this device says that it is still there.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::Duration;
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::WebSocket;

/// Longest wait for one step of signing in. A network that takes what is sent and answers nothing
/// (a hotel's sign-in page, a change of networks right then) must not hold the relay for ever.
const STEP: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(50);
/// Longest that nothing at all of what is sent is taken.
const STUCK: Duration = Duration::from_secs(30);
/// Seconds after which this device says again that it is there: twice within the relay's 90 s.
const STILL_HERE: u64 = 40;
/// Seconds without a word of the relay, two answers included, after which the line counts as dead.
const SILENT: u64 = 90;

/// A connection to the relay.
pub(crate) type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Connects to the relay at `url` (`ws://…`, `wss://…`).
pub(crate) fn connect(url: &str) -> Option<Socket> {
    let request = url.into_client_request().ok()?;
    let uri = request.uri();
    let usual = if uri.scheme_str() == Some("wss") {
        443
    } else {
        80
    };
    let port = uri.port_u16().unwrap_or(usual);
    let host = uri.host()?.trim_matches(['[', ']']);
    let mut found = (host, port).to_socket_addrs().ok()?;
    let stream = found.find_map(|at| TcpStream::connect_timeout(&at, STEP).ok())?;
    stream.set_read_timeout(Some(STEP)).ok()?;
    stream.set_write_timeout(Some(STEP)).ok()?;
    let (socket, _) = tungstenite::client_tls(request, stream).ok()?;
    Some(socket)
}

fn stream(socket: &mut Socket) -> Option<&mut TcpStream> {
    match socket.get_mut() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::Rustls(s) => Some(s.get_mut()),
        _ => None,
    }
}

/// The connection only looks for what arrived from now on instead of waiting for it.
pub(crate) fn poll(socket: &mut Socket) {
    if let Some(stream) = stream(socket) {
        let _ = stream.set_read_timeout(Some(POLL));
        let _ = stream.set_write_timeout(Some(STUCK));
        let _ = stream.set_nodelay(true);
    }
}

/// The address of this device the way to `there` starts at now (nothing is sent for it).
fn way_to(there: SocketAddr) -> Option<IpAddr> {
    let any: IpAddr = match there {
        SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let probe = UdpSocket::bind((any, 0)).ok()?;
    probe.connect(there).ok()?;
    Some(probe.local_addr().ok()?.ip())
}

/// Whether the way to the relay leads through another network by now: this device left the one the
/// connection was made in, and that one is dead without a word.
pub(crate) fn moved(socket: &mut Socket) -> bool {
    let Some(stream) = stream(socket) else {
        return false;
    };
    let (Ok(own), Ok(there)) = (stream.local_addr(), stream.peer_addr()) else {
        return false;
    };
    way_to(there).is_some_and(|now| now != own.ip())
}

/// `true` when there is only nothing to read or no room to write right now.
pub(crate) fn waiting(error: &tungstenite::Error) -> bool {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    matches!(error, tungstenite::Error::Io(e) if matches!(e.kind(), WouldBlock | TimedOut))
}

/// What the line needs now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Need {
    /// Nothing.
    Nothing,
    /// A word that this device is still there; the relay answers it.
    Word,
    /// Its end: nobody answers.
    End,
}

/// When this device spoke for itself and when the relay was heard, in seconds of the wall clock –
/// it goes on while the device sleeps, and what the relay ended meanwhile is noticed on waking.
pub(crate) struct Pulse {
    said: u64,
    heard: u64,
}

impl Pulse {
    pub(crate) fn new(now: u64) -> Self {
        Self {
            said: now,
            heard: now,
        }
    }

    /// Something of the relay arrived.
    pub(crate) fn heard(&mut self, now: u64) {
        self.heard = now;
    }

    /// What is needed at `now`; [`Need::Word`] counts as said.
    pub(crate) fn need(&mut self, now: u64) -> Need {
        if now < self.said || now < self.heard {
            // the clock was set back
            *self = Self::new(now);
            return Need::Word;
        }
        if now - self.heard >= SILENT {
            return Need::End;
        }
        if now - self.said < STILL_HERE {
            return Need::Nothing;
        }
        self.said = now;
        Need::Word
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Instant;

    #[test]
    fn a_network_that_answers_nothing_does_not_hold_the_relay() {
        let mute = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/v1/verbund/relais", mute.local_addr().unwrap());
        let began = Instant::now();
        assert!(connect(&url).is_none());
        let took = began.elapsed();
        assert!(took >= STEP && took < 2 * STEP, "{took:?}");
    }

    #[test]
    fn a_connection_made_in_another_network_is_noticed() {
        let line = |stream| {
            let role = tungstenite::protocol::Role::Client;
            WebSocket::from_raw_socket(MaybeTlsStream::Plain(stream), role, None)
        };
        let relay = TcpListener::bind("127.0.0.2:0").unwrap();
        let there = TcpStream::connect(relay.local_addr().unwrap()).unwrap();
        let (here, _) = relay.accept().unwrap();
        // from 127.0.0.1, as this machine reaches 127.0.0.2 now
        assert!(!moved(&mut line(there)));
        // from 127.0.0.2, while the way to 127.0.0.1 starts at 127.0.0.1
        assert!(moved(&mut line(here)));
    }

    #[test]
    fn a_line_says_twice_in_the_relays_ninety_seconds_that_it_is_there() {
        let mut line = Pulse::new(1000);
        let mut said = Vec::new();
        for now in 1000..1000 + 300 {
            // the relay answers each word
            match line.need(now) {
                Need::Word => {
                    said.push(now);
                    line.heard(now);
                }
                Need::Nothing => {}
                Need::End => panic!("ended at {now}"),
            }
        }
        assert_eq!(said[0], 1040);
        assert!(said.windows(2).all(|w| w[1] - w[0] <= 45), "{said:?}");
    }

    #[test]
    fn a_line_nobody_answers_on_ends_and_so_does_one_that_slept() {
        let mut line = Pulse::new(1000);
        let end = (1000..2000).find(|now| line.need(*now) == Need::End);
        assert_eq!(end, Some(1090));
        // two hours asleep: the relay ended the connection long ago
        let mut line = Pulse::new(1000);
        assert_eq!(line.need(1000 + 7200), Need::End);
        // a clock that is set back neither ends the line nor silences it
        let mut line = Pulse::new(1000);
        assert_eq!(line.need(400), Need::Word);
        assert_eq!(line.need(401), Need::Nothing);
        assert_eq!(line.need(440), Need::Word);
    }
}
