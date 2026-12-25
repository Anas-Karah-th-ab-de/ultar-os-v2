//! What the kernel's netlink code (`rtnl.rs`, `genl.rs`) takes from the rest of the kernel, stood in
//! for on the host (fuzz target `netlink`, OFFEN-PLAN 7.30 b): one calling process with its
//! descriptors, datagram queues that keep what they get, the network cards and addresses, and a
//! WLAN card whose answers and events the fuzzer chooses. As small as the kernel's own: if
//! `rtnl.rs` or `genl.rs` start to use more of the kernel, this crate stops building – and the CI
//! job `fuzz` with it.

/// Datagram queues of the netlink sockets (`pipe.rs`): every packet is kept for the checks.
pub mod pipe {
    use alloc::collections::VecDeque;
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::sync::atomic::AtomicU64;
    use spin::Mutex;

    /// A queue of packets.
    pub struct Pipe {
        /// Open reading ends.
        pub readers: AtomicU64,
        /// Open writing ends.
        pub writers: AtomicU64,
        cap: usize,
        /// The packets not read yet.
        pub packets: Mutex<VecDeque<Vec<u8>>>,
    }

    impl Pipe {
        /// A queue of packets with room for `cap` bytes.
        pub fn packets(cap: u64) -> Arc<Pipe> {
            Arc::new(Pipe {
                readers: AtomicU64::new(0),
                writers: AtomicU64::new(0),
                cap: cap as usize,
                packets: Mutex::new(VecDeque::new()),
            })
        }
        /// Appends one packet; `false` when it does not fit.
        pub fn push_packet(&self, data: &[u8]) -> bool {
            let mut q = self.packets.lock();
            if q.iter().map(Vec::len).sum::<usize>() + data.len() > self.cap {
                return false;
            }
            q.push_back(data.to_vec());
            true
        }
    }
}

/// The calling process: its descriptors and its id (`proc.rs`).
pub mod proc {
    use crate::pipe::Pipe;
    use alloc::sync::Arc;
    use alloc::vec::Vec;

    /// What a descriptor is (only what netlink uses).
    pub enum FdKind {
        /// The reading end of a queue.
        PipeR(Arc<Pipe>),
    }

    /// A descriptor.
    pub struct Fd {
        pub kind: FdKind,
        pub cloexec: bool,
        pub flags: u32,
    }

    /// The process.
    pub struct Proc {
        pub tgid: u64,
        pub fds: Vec<Option<Fd>>,
    }

    impl Proc {
        /// The descriptor `n`.
        pub fn fd(&mut self, n: u64) -> Option<&mut Fd> {
            self.fds.get_mut(n as u32 as usize)?.as_mut()
        }
        /// Adds `fd` at the lowest free number (at most 64 open).
        pub fn add_fd(&mut self, fd: Fd, _min: usize) -> i64 {
            if let Some(i) = self.fds.iter().position(Option::is_none) {
                self.fds[i] = Some(fd);
                return i as i64;
            }
            if self.fds.len() >= 64 {
                return -24;
            }
            self.fds.push(Some(fd));
            self.fds.len() as i64 - 1
        }
    }
}

/// The calling process and its memory (`syscall.rs`).
pub mod syscall_proc {
    use crate::proc::Proc;
    use alloc::vec::Vec;
    use spin::Mutex;

    pub(crate) static PROC: Mutex<Proc> = Mutex::new(Proc {
        tgid: 4242,
        fds: Vec::new(),
    });
    /// The calling process's memory as `syscall::get` reads it (address 0x1000 onwards).
    pub(crate) static MEMORY: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    /// `f` on the calling process.
    pub fn with<R>(f: impl FnOnce(&mut Proc) -> R) -> Option<R> {
        Some(f(&mut PROC.lock()))
    }

    /// `n` bytes of the caller's memory at `va` (`None`: not mapped).
    pub fn get(va: u64, n: usize) -> Option<Vec<u8>> {
        let start = usize::try_from(va.checked_sub(0x1000)?).ok()?;
        MEMORY
            .lock()
            .get(start..start.checked_add(n)?)
            .map(<[u8]>::to_vec)
    }
}

/// The caller's network namespace (`isolation/net.rs`).
pub mod isolation {
    pub mod net {
        use core::sync::atomic::{AtomicU64, Ordering};

        /// The host's namespace.
        pub const HOST: u64 = 0;
        pub(crate) static NS: AtomicU64 = AtomicU64::new(HOST);

        /// The network side of a process.
        pub struct NetView {
            pub ns: u64,
        }

        impl NetView {
            /// The caller's view.
            pub fn current() -> NetView {
                NetView {
                    ns: NS.load(Ordering::Relaxed),
                }
            }
        }
    }

    /// `isolation/rights.rs`: the one right `genl.rs` asks for.
    pub mod rights {
        /// A right.
        pub struct Rights;
        impl Rights {
            /// To manage the network.
            pub const NET_ADMIN: Rights = Rights;
        }
    }

    /// `isolation/calls.rs`: whether the calling process holds it.
    pub mod calls {
        use core::sync::atomic::{AtomicBool, Ordering};
        pub(crate) static HOLDS: AtomicBool = AtomicBool::new(true);
        pub fn holds(_: super::rights::Rights) -> bool {
            HOLDS.load(Ordering::Relaxed)
        }
    }

    /// `isolation/links.rs`: whose links on a disk belong to an app.
    pub mod links {
        /// The user ids of apps begin at 20000 (`rootfs/etc/ultar/ids.toml`).
        pub fn of_an_app(owner: u32) -> bool {
            owner >= 20000
        }
    }
}

/// The addresses of the cards (`dhcp.rs`).
/// `net.rs`: the MTU of an interface.
pub mod net {
    pub fn mtu(_n: usize) -> u32 {
        1500
    }
}

/// `ip6.rs`: one address and one router.
pub mod ip6 {
    pub fn on() -> bool {
        true
    }
    pub fn addresses(n: usize) -> Vec<([u8; 16], u8, bool)> {
        vec![([0x20; 16], 64, false); usize::from(n == 0)]
    }
    pub fn routes() -> Vec<([u8; 16], u8, [u8; 16], usize)> {
        vec![([0; 16], 0, [0xfe; 16], 0)]
    }
}

pub mod dhcp {
    use alloc::vec::Vec;
    use spin::Mutex;

    /// The address of a card.
    #[derive(Clone, Copy)]
    pub struct Config {
        pub ip: [u8; 4],
        pub mask: [u8; 4],
        pub gw: [u8; 4],
    }

    pub(crate) static IFS: Mutex<Vec<Option<Config>>> = Mutex::new(Vec::new());

    /// (card, address, metric) of every card with an address.
    pub fn configs() -> Vec<(usize, Config, u32)> {
        IFS.lock()
            .iter()
            .enumerate()
            .filter_map(|(n, c)| c.map(|c| (n, c, 100 + n as u32)))
            .collect()
    }

    /// The address of card `n`.
    pub fn if_config(n: usize) -> Option<Config> {
        IFS.lock().get(n).copied().flatten()
    }
}

/// The routing table (`route.rs`): the connected network and a default route per card.
pub mod route {
    use alloc::vec::Vec;

    /// A route.
    pub struct Route {
        pub dst: [u8; 4],
        pub mask: [u8; 4],
        pub gw: [u8; 4],
        pub nic: usize,
        pub metric: u32,
    }

    /// The whole table.
    pub fn table() -> Vec<Route> {
        let mut t = Vec::new();
        for (nic, c, metric) in crate::dhcp::configs() {
            let dst = core::array::from_fn(|i| c.ip[i] & c.mask[i]);
            t.push(Route {
                dst,
                mask: c.mask,
                gw: [0; 4],
                nic,
                metric,
            });
            if c.gw != [0; 4] {
                t.push(Route {
                    dst: [0; 4],
                    mask: [0; 4],
                    gw: c.gw,
                    nic,
                    metric,
                });
            }
        }
        t
    }
}

/// The WLAN card (`drivers/wlan.rs`): what it answers and the events it reports come from the fuzzer.
pub mod drivers {
    pub mod wlan {
        use alloc::collections::VecDeque;
        use alloc::string::String;
        use alloc::vec::Vec;
        use spin::Mutex;
        use ultar_iwl::frame::Bss;
        use ultar_iwl::regulatory::Rules;
        use ultar_iwl::Mac;
        pub use ultar_iwl_pcie::dev::{Event, ETH_P_PAE};
        use ultar_iwl_pcie::host::{Order, Seen};
        use ultar_iwl_pcie::wish::Wish;

        /// The card as the fuzzer set it up.
        pub struct Card {
            pub present: bool,
            /// Every call fails (the firmware does not answer).
            pub failing: bool,
            pub mac: Mac,
            pub results: Vec<Bss>,
            pub events: VecDeque<Event>,
            pub link: Option<(Mac, u8, i8)>,
            /// What it was told to do beside connecting.
            pub wish: Wish,
            /// The country it is in.
            pub country: Option<Rules>,
        }

        pub(crate) static CARD: Mutex<Card> = Mutex::new(Card {
            present: true,
            failing: false,
            mac: [2, 0, 0, 0, 0, 7],
            results: Vec::new(),
            events: VecDeque::new(),
            link: None,
            wish: Wish {
                save_power: false,
                country: false,
            },
            country: None,
        });

        fn answer() -> Result<(), String> {
            if CARD.lock().failing {
                Err(String::from("no answer"))
            } else {
                Ok(())
            }
        }

        pub fn present() -> bool {
            CARD.lock().present
        }
        pub fn events_waiting() -> bool {
            !CARD.lock().events.is_empty()
        }
        pub fn mac() -> Option<Mac> {
            Some(CARD.lock().mac)
        }
        pub fn scan() -> Result<(), String> {
            answer()
        }
        pub fn scan_results() -> Vec<Bss> {
            CARD.lock().results.clone()
        }
        pub fn connect(bssid: Mac, _ssid: &[u8], _rsn: Option<&[u8]>) -> Result<(), String> {
            answer()?;
            CARD.lock().link = Some((bssid, 36, -50));
            Ok(())
        }
        pub fn authenticate(
            _bssid: Mac,
            _algorithm: u16,
            _transaction: u16,
            _status: u16,
            _body: &[u8],
        ) -> Result<(), String> {
            answer()
        }
        pub fn associate(
            bssid: Mac,
            ssid: &[u8],
            rsn: Option<&[u8]>,
            _mfp: bool,
        ) -> Result<(), String> {
            connect(bssid, ssid, rsn)
        }
        pub fn disconnect(_reason: u16) {
            CARD.lock().link = None;
        }
        pub fn try_disconnect(reason: u16) -> bool {
            disconnect(reason);
            true
        }
        pub fn send_eapol(_to: Mac, _eapol: &[u8], _encrypt: bool) -> Result<(), String> {
            answer()
        }
        pub fn install_key(_group: bool, _idx: u8, _key: &[u8], _rsc: u64) -> Result<(), String> {
            answer()
        }
        pub fn authorize() -> Result<(), String> {
            answer()
        }
        pub fn link() -> Option<(Mac, u8, i8)> {
            CARD.lock().link
        }
        pub fn try_next_event() -> Option<Event> {
            CARD.lock().events.pop_front()
        }
        /// As an access point (`genl/host.rs`) it takes every order and has the other end of its link as a guest.
        pub fn host(_order: Order) -> Result<(), String> {
            answer()
        }
        pub fn guests() -> Vec<Seen> {
            let of = |(mac, _, signal_dbm)| Seen { mac, idle_ms: 1000, signal_dbm, open: true };
            CARD.lock().link.map(of).into_iter().collect()
        }
        pub fn wished() -> Wish {
            CARD.lock().wish
        }
        pub fn wish(wish: Wish) -> Result<(), String> {
            CARD.lock().wish = wish;
            answer()
        }
        pub fn rules() -> Option<Rules> {
            let c = CARD.lock();
            c.country.clone().filter(|_| c.wish.country)
        }

        /// The scan results from now on (fuzzer).
        pub fn set_results(results: Vec<Bss>) {
            CARD.lock().results = results;
        }
        /// An event the card reports (fuzzer); at most 16 wait.
        pub fn push_event(e: Event) {
            let mut c = CARD.lock();
            if c.events.len() < 16 {
                c.events.push_back(e);
            }
        }
    }
}

/// One network card in `driver::NET`.
pub struct Card {
    pub name: alloc::string::String,
    pub mac: [u8; 6],
    pub link: Option<bool>,
}

impl crate::driver::NetDev for Card {
    fn name(&self) -> alloc::string::String {
        self.name.clone()
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link(&self) -> Option<bool> {
        self.link
    }
}

/// Starts a run from nothing: no sockets of this process, the given cards and addresses, a WLAN
/// card (or none), the caller in the host's namespace or another one.
pub fn reset(
    cards: alloc::vec::Vec<(Card, Option<dhcp::Config>)>,
    wlan: Option<drivers::wlan::Card>,
    host: bool,
) {
    use alloc::boxed::Box;
    let mut configs = alloc::vec::Vec::new();
    let mut net = crate::driver::NET.lock();
    net.clear();
    for (card, config) in cards {
        net.push(Box::new(card));
        configs.push(config);
    }
    *dhcp::IFS.lock() = configs;
    let card = wlan.unwrap_or(drivers::wlan::Card {
        present: false,
        failing: true,
        mac: [0; 6],
        results: alloc::vec::Vec::new(),
        events: alloc::collections::VecDeque::new(),
        link: None,
        wish: Default::default(),
        country: None,
    });
    *drivers::wlan::CARD.lock() = card;
    isolation::net::NS.store(
        if host { 0 } else { 7 },
        core::sync::atomic::Ordering::Relaxed,
    );
    isolation::calls::HOLDS.store(true, core::sync::atomic::Ordering::Relaxed);
    // closing every descriptor ends the sockets of the last run (rtnl drops dead ones itself)
    syscall_proc::PROC.lock().fds.clear();
    syscall_proc::MEMORY.lock().clear();
}

/// Puts `bytes` at address 0x1000 of the caller's memory (for `setsockopt`).
pub fn set_memory(bytes: &[u8]) {
    *syscall_proc::MEMORY.lock() = bytes.to_vec();
}

/// Closes descriptor `fd`.
pub fn close(fd: u64) {
    if let Some(slot) = syscall_proc::PROC.lock().fds.get_mut(fd as usize) {
        *slot = None;
    }
}

/// The queue behind descriptor `fd`.
pub fn queue(fd: u64) -> Option<alloc::sync::Arc<pipe::Pipe>> {
    let mut p = syscall_proc::PROC.lock();
    let proc::FdKind::PipeR(q) = &p.fd(fd)?.kind;
    Some(q.clone())
}
