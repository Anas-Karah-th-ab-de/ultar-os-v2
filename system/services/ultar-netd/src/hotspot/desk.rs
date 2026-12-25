//! Where the guests get their addresses: the DHCP server of `ultar-netproto` with a socket, on a
//! thread of its own. It hears only what the kernel lets through from the guests' card
//! (`karte <name> nimmt udp 67 …`), and what it sends to everybody leaves over that card alone: the
//! one its own address belongs to.

use super::subnet::PREFIX;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use ultar_netproto::dhcp::server::{Config, Guest, Server};

/// Ports of the server and of its clients.
const SERVER: u16 = 67;
const CLIENT: u16 = 68;
/// How long an address is given out (seconds): a phone asks again after half of it.
const LEASE: u32 = 3600;
/// How often what ran out is looked for (seconds).
const TIDY: i64 = 60;

/// The open desk; it closes when this is dropped.
pub struct Desk {
    guests: Arc<Mutex<Vec<Guest>>>,
    /// The port it listens on.
    pub port: u16,
    _open: UnixStream,
}

/// Said whenever a guest came or went.
pub type News = Arc<dyn Fn() + Send + Sync>;

/// Where a desk is.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// This device's address among the guests.
    pub address: Ipv4Addr,
    /// The address the socket is at and its port (else than `address`: tests).
    pub socket: SocketAddr,
    /// Where an answer to somebody without an address goes.
    pub everybody: SocketAddr,
}

impl Place {
    /// The place for `address`.
    pub fn of(address: Ipv4Addr) -> Place {
        Place {
            address,
            socket: (address, SERVER).into(),
            everybody: (Ipv4Addr::BROADCAST, CLIENT).into(),
        }
    }
}

fn config(server: Ipv4Addr) -> Config {
    let [a, b, c, _] = server.octets();
    Config {
        server,
        prefix: PREFIX,
        first: Ipv4Addr::new(a, b, c, 10),
        last: Ipv4Addr::new(a, b, c, 250),
        lease: LEASE,
        dns: Vec::new(),
    }
}

impl Desk {
    /// Opens it at `place`.
    pub fn open(place: Place, news: News) -> std::io::Result<Desk> {
        let invalid = |_| std::io::Error::from(std::io::ErrorKind::InvalidInput);
        let server = Server::new(config(place.address)).map_err(invalid)?;
        let socket = UdpSocket::bind(place.socket)?;
        socket.set_broadcast(true)?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let (open, end) = UnixStream::pair()?;
        let guests = Arc::new(Mutex::new(Vec::new()));
        let mut desk = Open {
            server,
            socket,
            guests: guests.clone(),
            everybody: place.everybody,
            news,
            begun: Instant::now(),
        };
        std::thread::Builder::new()
            .name("guests".into())
            .stack_size(256 * 1024)
            .spawn(move || desk.run(&end))?;
        Ok(Desk {
            guests,
            port,
            _open: open,
        })
    }

    /// The guests with an address.
    pub fn guests(&self) -> Vec<Guest> {
        self.guests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct Open {
    server: Server,
    socket: UdpSocket,
    guests: Arc<Mutex<Vec<Guest>>>,
    everybody: SocketAddr,
    news: News,
    begun: Instant,
}

impl Open {
    fn run(&mut self, end: &UnixStream) {
        let wait = Timespec {
            tv_sec: TIDY,
            tv_nsec: 0,
        };
        loop {
            let mut fds = [
                PollFd::new(end, PollFlags::IN),
                PollFd::new(&self.socket, PollFlags::IN),
            ];
            let ready = poll(&mut fds, Some(&wait));
            if ready.is_ok() && !fds[0].revents().is_empty() {
                return; // (the other end is gone)
            }
            self.questions();
            self.server.expire(self.begun.elapsed().as_secs());
            self.tell();
        }
    }

    fn questions(&mut self) {
        let mut b = [0; 1500];
        for _ in 0..32 {
            let Ok((n, _)) = self.socket.recv_from(&mut b) else {
                return;
            };
            let now = self.begun.elapsed().as_secs();
            if let Some(answer) = self.server.handle(&b[..n], now) {
                let to = match answer.to {
                    Ipv4Addr::BROADCAST => self.everybody,
                    guest => (guest, CLIENT).into(),
                };
                let _ = self.socket.send_to(&answer.bytes, to);
            }
        }
    }

    fn tell(&self) {
        let now = self.server.guests();
        let mut said = self.guests.lock().unwrap_or_else(PoisonError::into_inner);
        if *said != now {
            *said = now;
            drop(said);
            (self.news)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use ultar_netproto::dhcp::client::{Action, Client};

    #[test]
    fn a_guest_gets_an_address_over_the_socket_and_is_listed() {
        let phone = UdpSocket::bind("127.0.0.1:0").unwrap();
        phone
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let place = Place {
            address: Ipv4Addr::new(10, 42, 0, 1),
            socket: "127.0.0.1:0".parse().unwrap(),
            everybody: phone.local_addr().unwrap(),
        };
        let told = Arc::new(AtomicUsize::new(0));
        let count = told.clone();
        let news: News = Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let desk = Desk::open(place, news).unwrap();
        let mut client = Client::new([2, 0, 0, 0, 0, 7], 1, 0);
        let mut out = client.poll(0);
        let lease = 'got: loop {
            for a in std::mem::take(&mut out) {
                match a {
                    Action::Configure(l) => break 'got l,
                    Action::Broadcast(b) | Action::Unicast(_, b) => {
                        phone.send_to(&b, ("127.0.0.1", desk.port)).unwrap();
                        let mut answer = [0; 1500];
                        let n = phone.recv(&mut answer).unwrap();
                        out.extend(client.receive(&answer[..n], 0));
                    }
                    Action::Deconfigure => {}
                }
            }
        };
        assert_eq!(lease.address, Ipv4Addr::new(10, 42, 0, 10));
        let end = Instant::now() + Duration::from_secs(5);
        while told.load(Ordering::SeqCst) == 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        let guests = desk.guests();
        assert_eq!((guests.len(), guests[0].address), (1, lease.address));
        // closed: the port is free again
        let at = (IpAddr::from([127, 0, 0, 1]), desk.port);
        drop(desk);
        let end = Instant::now() + Duration::from_secs(5);
        while UdpSocket::bind(at).is_err() {
            assert!(Instant::now() < end, "the thread ended");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
