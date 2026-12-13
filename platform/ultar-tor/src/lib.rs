//! # ultar-tor – the internet without the device's address
//!
//! Runs the Tor client of the Tor Project in pure Rust (Arti) and offers it to the app as a
//! SOCKS5 port on the loopback device. The port takes only the app's own secret (a random
//! user name and password made at start), so no other program on the device can use it.
//! Every site gets its own circuit (as Tor Browser does): two sites cannot link the visits
//! through a shared exit. Names are resolved by Tor (`socks5h`), never by the device. The
//! port refuses addresses of the device and the local network.
//!
//! Until Tor is ready, connections wait (up to [`READY_WAIT`]); if Tor cannot start, they
//! fail: nothing ever goes out without Tor.
//!
//! A second port speaks HTTP `CONNECT` with the same secret and the same rules, for engines
//! that only know HTTP proxies (the Servo engine of the browser, [`Tor::http_proxy_url`]).
//!
//! A third front speaks the same `CONNECT` on a Unix socket at a path the app gives
//! ([`Tor::unix_proxy`], mode 0600, no secret): for an engine in a cell without any network,
//! whose only way out is that file.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod http;
mod socks;
mod unix;
mod why;

use arti_client::config::TorClientConfigBuilder;
use arti_client::{IsolationToken, StreamPrefs, TorClient};
use std::collections::HashMap;
use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::watch;

/// Longest wait of a connection for Tor to get ready.
pub const READY_WAIT: Duration = Duration::from_secs(120);

/// Where Tor stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Connecting to the Tor network.
    Starting,
    /// Ready: connections go out.
    Ready,
    /// Tor did not start (the reason); nothing goes out.
    Failed(String),
}

/// The running Tor client and its two ports (SOCKS5 and HTTP `CONNECT`).
pub struct Tor {
    port: u16,
    http_port: u16,
    user: String,
    password: String,
    state: watch::Receiver<State>,
    /// Hands Unix sockets to the Tor thread ([`Tor::unix_proxy`]).
    unix: tokio::sync::mpsc::UnboundedSender<std::os::unix::net::UnixListener>,
}

/// Which protocol a port speaks.
#[derive(Clone, Copy)]
enum Front {
    Socks,
    Http,
}

/// What the process finds of its user database, for the error above: each file readable or the
/// error (no content leaves this function).
fn user_db_state() -> String {
    ["/etc/passwd", "/etc/group"]
        .iter()
        .map(|f| match std::fs::read(f) {
            Ok(b) => format!("{f}: {} Bytes", b.len()),
            Err(e) => format!("{f}: {e}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn loopback_listener() -> std::io::Result<(std::net::TcpListener, u16)> {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

impl Tor {
    /// Starts Tor with its state and cache below `dir` (made if missing) and opens the ports.
    pub fn start(dir: &Path) -> std::io::Result<Tor> {
        install_crypto();
        why::install();
        let (listener, port) = loopback_listener()?;
        let (http_listener, http_port) = loopback_listener()?;
        let (user, password) = (secret()?, secret()?);
        let (tx, state) = watch::channel(State::Starting);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("ultar-tor")
            .build()?;
        // Arti builds its default configuration once more inside `TorClient` and unwraps it; with
        // `panic = "abort"` a failure there ends the whole app (Beelink 10.12.2026, PR #82: no
        // passwd in the cell). The same build here turns it into an error the app can show.
        TorClientConfigBuilder::default()
            .build()
            .map_err(|e| std::io::Error::other(format!("tor config: {e} ({})", user_db_state())))?;
        let mut builder =
            TorClientConfigBuilder::from_directories(dir.join("state"), dir.join("cache"));
        // No group is trusted: group-accessible files count as world-accessible, stricter than
        // the default trust of a group named like the user (OFFEN-PLAN 7.20). The lookup of the
        // default still needs a user database: the launcher writes one into the cell of a
        // native app with network (`CellPlan::user_db`).
        builder.storage().permissions().trust_no_group_id();
        let config = builder
            .build()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        // the same with links to relays on ports 80 and 443 only: taken when the network lets
        // nothing else out (see `FILTERED_AFTER`)
        builder.path_rules().set_reachable_addrs(web_ports());
        let only_web = builder
            .build()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let secret = (user.clone(), password.clone());
        let listeners = [listener, http_listener];
        let (unix, unix_rx) = tokio::sync::mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("ultar-tor".into())
            .spawn(move || {
                runtime.block_on(run(listeners, [config, only_web], tx, secret, unix_rx))
            })?;
        Ok(Tor {
            port,
            http_port,
            user,
            password,
            state,
            unix,
        })
    }

    /// Opens the third front: HTTP `CONNECT` on a Unix socket at `path` (made with mode 0600; a
    /// left-over socket of an earlier run is replaced). The path must be absolute and clean, in
    /// an existing folder. No secret is asked: only whoever can reach the file can use it, so
    /// give the folder to the engine's cell and to nobody else. Same refusals and circuits as
    /// the other fronts.
    pub fn unix_proxy(&self, path: &Path) -> std::io::Result<()> {
        let listener = unix::bind(path)?;
        self.unix
            .send(listener)
            .map_err(|_| std::io::Error::other("tor thread ended"))
    }

    /// The proxy address for an HTTP client (`socks5h://user:password@127.0.0.1:port`).
    pub fn proxy_url(&self) -> String {
        format!(
            "socks5h://{}:{}@127.0.0.1:{}",
            self.user, self.password, self.port
        )
    }

    /// The proxy address for an engine that speaks HTTP `CONNECT`
    /// (`http://user:password@127.0.0.1:port`).
    pub fn http_proxy_url(&self) -> String {
        format!(
            "http://{}:{}@127.0.0.1:{}",
            self.user, self.password, self.http_port
        )
    }

    /// Where Tor stands now.
    pub fn state(&self) -> State {
        self.state.borrow().clone()
    }
}

/// The Tor thread: bootstraps the client and serves both ports (`[socks, http]`) until the app
/// ends.
async fn run(
    listeners: [std::net::TcpListener; 2],
    config: [arti_client::config::TorClientConfig; 2],
    tx: watch::Sender<State>,
    secret: (String, String),
    mut unix_requests: tokio::sync::mpsc::UnboundedReceiver<std::os::unix::net::UnixListener>,
) {
    let [socks_listener, http_listener] = listeners;
    let tokio_listeners = tokio::net::TcpListener::from_std(socks_listener)
        .and_then(|s| Ok((s, tokio::net::TcpListener::from_std(http_listener)?)));
    let Ok((socks_listener, http_listener)) = tokio_listeners else {
        let _ = tx.send(State::Failed("port".into()));
        return;
    };
    let client: Shared = Arc::new(Mutex::new(None));
    let ready = tx.subscribe();
    let boot = client.clone();
    tokio::spawn(async move {
        // one line on standard error either way: the app's log (`ulog query --service app-<id>`)
        // is then the evidence that Tor runs (device check list T1; before, success left no line)
        match bootstrap(config).await {
            Ok(c) => {
                *boot.lock().unwrap_or_else(PoisonError::into_inner) = Some(c);
                let _ = tx.send(State::Ready);
                let _ = writeln!(std::io::stderr(), "ultar-tor: bootstrapped");
            }
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "ultar-tor: bootstrap failed: {e}");
                let _ = tx.send(State::Failed(e.to_string()));
            }
        }
    });
    let port = Port {
        client,
        ready,
        secret,
        circuits: Circuits::default(),
    };
    tokio::spawn(serve(http_listener, port.clone(), Front::Http));
    let unix_port = port.clone();
    tokio::spawn(async move {
        while let Some(listener) = unix_requests.recv().await {
            let Ok(listener) = tokio::net::UnixListener::from_std(listener) else {
                continue;
            };
            let port = unix_port.clone();
            tokio::spawn(unix::serve(listener, move |host, p| {
                port.clone().open(host, p)
            }));
        }
    });
    serve(socks_listener, port, Front::Socks).await;
}

/// How long Arti may call the network filtered before only relays on web ports are used.
const FILTERED_AFTER: Duration = Duration::from_secs(40);

/// Whether Arti's bootstrap status says that links to relays do not get through.
fn looks_filtered(status: &str) -> bool {
    let s = status.to_ascii_lowercase();
    s.contains("filtered") || s.contains("blocked")
}

/// `*:80` and `*:443`: the relays a network that lets only web traffic out can reach.
fn web_ports() -> Vec<tor_netdoc::types::policy::AddrPortPattern> {
    ["*:80", "*:443"]
        .iter()
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// How often the bootstrap is looked at while it runs.
const PROGRESS_EVERY: Duration = Duration::from_secs(2);
/// After this long without a change the last state is said again.
const PROGRESS_REPEAT: Duration = Duration::from_secs(30);

type Client = Arc<TorClient<tor_rtcompat::PreferredRuntime>>;

/// Builds the client and bootstraps it. While that runs, standard error says where it stands:
/// a bootstrap that neither ended nor failed left no line at all (device report HW-5f70e717 T1:
/// 60 s after the start the app's log had no word of Tor, and nothing told why).
async fn bootstrap(
    [config, only_web]: [arti_client::config::TorClientConfig; 2],
) -> arti_client::Result<Client> {
    let client = TorClient::builder()
        .config(config)
        .create_unbootstrapped()?;
    let progress = tokio::spawn(report_progress(client.clone(), only_web));
    let outcome = client.bootstrap().await;
    progress.abort();
    outcome.map(|()| client)
}

/// One line whenever the state of the bootstrap changes, and one every [`PROGRESS_REPEAT`] while
/// it does not (Arti's own words: the share done, what it waits for, why it is stuck). No
/// address and no name of a site is in them.
async fn report_progress(client: Client, only_web: arti_client::config::TorClientConfig) {
    let start = std::time::Instant::now();
    let mut said = (String::new(), start);
    let mut filtered_since: Option<std::time::Instant> = None;
    let mut restricted = false;
    loop {
        tokio::time::sleep(PROGRESS_EVERY).await;
        let state = client.bootstrap_status().to_string();
        // a network that lets only web ports out (HW-9/HW-10 T1: the Beelink's cable network let
        // port 443 through, not 80, not 9001, not ICMP; Arti stayed at "filtered"): relays on
        // ports 80 and 443 only, once
        if looks_filtered(&state) {
            let since = *filtered_since.get_or_insert_with(std::time::Instant::now);
            if !restricted && since.elapsed() >= FILTERED_AFTER {
                restricted = true;
                let r =
                    client.reconfigure(&only_web, arti_client::config::Reconfigure::WarnOnFailures);
                let _ = writeln!(
                    std::io::stderr(),
                    "ultar-tor: the network seems filtered - relays on ports 80 and 443 only ({})",
                    match r {
                        Ok(()) => "set".to_string(),
                        Err(e) => e.to_string(),
                    }
                );
            }
        } else {
            filtered_since = None;
        }
        if state != said.0 || said.1.elapsed() >= PROGRESS_REPEAT {
            let waited = start.elapsed().as_secs();
            let _ = writeln!(
                std::io::stderr(),
                "ultar-tor: bootstrap after {waited} s: {state}"
            );
            said = (state, std::time::Instant::now());
        }
    }
}

/// Arti's TLS links need the process-wide crypto provider of rustls (without one its first
/// connection panics). An app that installed its own keeps it.
fn install_crypto() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    let provider = crypto_provider();
    // a provider installed meanwhile by another thread is as good
    let _ = provider.install_default();
}
/// The TLS crypto of rustls: Graviola where the CPU has its instructions, else RustCrypto (the
/// only one on CPUs Graviola has no code for, such as the ARMv7 of TV boxes).
fn crypto_provider() -> rustls::crypto::CryptoProvider {
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    if graviola_usable() {
        return rustls_graviola::default_provider();
    }
    rustls_rustcrypto::provider()
}

/// Whether Graviola can run: the CPU has its instructions (the same test as the browser's reader).
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn graviola_usable() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("aes")
            && std::arch::is_x86_feature_detected!("pclmulqdq")
            && std::arch::is_x86_feature_detected!("bmi1")
            && std::arch::is_x86_feature_detected!("adx")
            && std::arch::is_x86_feature_detected!("avx")
            && std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        std::arch::is_aarch64_feature_detected!("neon")
            && std::arch::is_aarch64_feature_detected!("aes")
            && std::arch::is_aarch64_feature_detected!("pmull")
            && std::arch::is_aarch64_feature_detected!("sha2")
    }
}

/// A random secret of 32 hex digits.
fn secret() -> std::io::Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

type Shared = Arc<Mutex<Option<Client>>>;

type Circuits = Arc<Mutex<HashMap<String, IsolationToken>>>;

/// What every connection of a port shares.
#[derive(Clone)]
struct Port {
    client: Shared,
    ready: watch::Receiver<State>,
    secret: (String, String),
    circuits: Circuits,
}

impl Port {
    /// A Tor stream to `host:port` on the site's own circuit, once Tor is ready.
    async fn open(self, host: String, port: u16) -> Result<arti_client::DataStream, &'static str> {
        let mut ready = self.ready;
        wait_ready(&mut ready).await?;
        let tor = self
            .client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or("tor")?;
        let mut prefs = StreamPrefs::new();
        prefs.set_isolation(circuit_of(&self.circuits, &host));
        tor.connect_with_prefs((host.as_str(), port), &prefs)
            .await
            .map_err(|_| "connect")
    }
}

async fn serve(listener: tokio::net::TcpListener, port: Port, front: Front) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            continue;
        };
        if !is_loopback(peer) {
            continue;
        }
        let port = port.clone();
        tokio::spawn(async move {
            let secret = port.secret.clone();
            let open = |host, p| port.open(host, p);
            let _ = match front {
                Front::Socks => socks::handle(stream, &secret, open).await,
                Front::Http => http::handle(stream, Some(&secret), open).await,
            };
        });
    }
}

fn is_loopback(peer: SocketAddr) -> bool {
    peer.ip().is_loopback()
}

async fn wait_ready(ready: &mut watch::Receiver<State>) -> Result<(), &'static str> {
    let waited = tokio::time::timeout(READY_WAIT, ready.wait_for(|s| *s != State::Starting)).await;
    match waited {
        Ok(Ok(s)) if *s == State::Ready => Ok(()),
        _ => Err("tor not ready"),
    }
}

/// The circuit of a site: the registrable part of the name (`a.b.example.org` → `example.org`).
fn circuit_of(circuits: &Mutex<HashMap<String, IsolationToken>>, host: &str) -> IsolationToken {
    let site = site_of(host);
    let mut map = circuits.lock().unwrap_or_else(PoisonError::into_inner);
    *map.entry(site).or_insert_with(IsolationToken::new)
}

/// The last two labels of a host name (a simple first-party key).
pub fn site_of(host: &str) -> String {
    let labels: Vec<&str> = host.trim_end_matches('.').rsplit('.').take(2).collect();
    labels
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(".")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_and_secrets() {
        assert_eq!(site_of("ar.m.wikipedia.org"), "wikipedia.org");
        assert_eq!(site_of("Example.COM."), "example.com");
        let (a, b) = (secret().unwrap_or_default(), secret().unwrap_or_default());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn filtered_network_and_web_ports() {
        assert!(looks_filtered(
            "Stuck at 8%: Our internet connection seems filtered (our internet connection seems to be filtered)"
        ));
        assert!(!looks_filtered(
            "8%: handshaking with Tor relays; directory is fetching a consensus"
        ));
        let p = web_ports();
        assert_eq!(p.len(), 2);
        assert_eq!(
            p.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
            ["*:80", "*:443"]
        );
    }
}
