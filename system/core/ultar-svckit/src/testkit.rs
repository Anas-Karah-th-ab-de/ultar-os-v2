//! Test support for the process tests of the services (feature `testkit`, never in a
//! program): an in-process broker whose identities are tokens, stand-in services, and
//! the real service binaries as child processes (with `--allow-root` when the test runs
//! as root, so the same tests run as root and as a plain user).
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity};
use ultar_bus::{IncomingRequest, Policy, TokenIdentity};

/// Longest wait of a test step.
pub const WAIT: Duration = Duration::from_secs(20);

/// Polls `f` until it is true or `timeout` passed.
pub fn wait_until(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f()
}

/// The program that makes a link where only a cell may (`ultar-launcher`, example `zellverweis`).
pub const LINK_PROGRAM: &str = "ULTAR_TEST_LINK";

/// Makes the link `at` → `target` for a test that checks links are refused.
///
/// On the Ultar kernel nobody outside a cell makes a link on a disk: `symlink` says `EPERM`
/// there, on the data disk as well. The program named by [`LINK_PROGRAM`] then makes it in a cell
/// of its own. Where there is no link afterwards the test does not pass silently: it stops with
/// „NICHT GEPRÜFT“.
pub fn link(target: &Path, at: &Path) {
    let Err(refused) = std::os::unix::fs::symlink(target, at) else {
        return;
    };
    let how = match std::env::var_os(LINK_PROGRAM) {
        Some(program) => match Command::new(program).args([target, at]).output() {
            Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            Err(e) => e.to_string(),
        },
        None => format!("{LINK_PROGRAM} nennt kein Programm dafür"),
    };
    assert_eq!(
        std::fs::read_link(at).ok().as_deref(),
        Some(target),
        "NICHT GEPRÜFT: kein Verweis {} ({refused}; {how}) – dass Verweise abgelehnt werden, ist \
         so nicht belegt",
        at.display()
    );
}

/// A TCP and UDP port that is free now and that the system does not hand out by itself,
/// for a service that a test starts with `--port`.
///
/// A port from `bind(…:0)` lies in the range of the kernel's own ports
/// (`/proc/sys/net/ipv4/ip_local_port_range`): once the test lets it go, any `bind(…:0)` or
/// outgoing connection on the machine (another test, another CI job) may take it before
/// the service binds it. Ports outside that range are taken only by name; the ports of one
/// test process differ from each other, and the start depends on the process id.
pub fn free_port() -> u16 {
    use std::net::{Ipv4Addr, TcpListener, UdpSocket};
    use std::sync::atomic::AtomicUsize;
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let range = std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range");
    let (low, high) = range
        .ok()
        .and_then(|t| {
            let mut n = t.split_whitespace().map(|w| w.parse::<u16>().ok());
            Some((n.next()??, n.next()??))
        })
        .unwrap_or((32_768, 60_999));
    let ports: Vec<u16> = (20_000..low.max(20_000))
        .chain(high.saturating_add(1).max(20_000)..=u16::MAX)
        .collect();
    assert!(!ports.is_empty(), "no port outside {low}-{high}");
    let start = std::process::id() as usize * 7_919;
    for _ in 0..ports.len() {
        let port = ports[(start + NEXT.fetch_add(1, Ordering::SeqCst)) % ports.len()];
        let any = (Ipv4Addr::UNSPECIFIED, port);
        if TcpListener::bind(any).is_ok() && UdpSocket::bind(any).is_ok() {
            return port;
        }
    }
    panic!("no free port outside {low}-{high}");
}

/// A broker, a directory and the stand-ins of one test.
pub struct World {
    broker: Option<Broker>,
    pub socket: PathBuf,
    pub dir: PathBuf,
    stop: Arc<AtomicBool>,
}

/// A service binary running as a child process.
pub struct Daemon(pub Child);

impl Daemon {
    /// Sends `SIGTERM` and returns the exit code (`None`: killed or still running after `WAIT`).
    pub fn terminate(&mut self) -> Option<i32> {
        let _ = Command::new("kill")
            .args(["-TERM", &self.0.id().to_string()])
            .status();
        let end = Instant::now() + WAIT;
        while Instant::now() < end {
            if let Ok(Some(status)) = self.0.try_wait() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    /// The most memory it has had so far (KiB; its program file counts as far as it was read):
    /// it has to fit the `memory.max` of the service file.
    pub fn peak_kib(&self) -> Option<u64> {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.0.id())).ok()?;
        let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
        line.trim().strip_suffix(" kB")?.trim().parse().ok()
    }

    /// Ends it at once (`SIGKILL`), like a crash.
    pub fn crash(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// True when the test runs as root.
pub fn is_root() -> bool {
    ultar_service::effective_uid() == 0
}

impl World {
    /// A broker with `policy`; every name in `identities` is its own token.
    pub fn new(tag: &str, policy: &str, identities: &[&str]) -> World {
        World::with_programs(tag, policy, identities, &[])
    }

    /// Like [`World::new`], for programs that show no token (an app, the system dialog: on a
    /// device the broker knows them by their user): each of `programs` has a socket of its own
    /// ([`World::socket_of`]), and whoever connects there is that identity.
    pub fn with_programs(tag: &str, policy: &str, identities: &[&str], programs: &[&str]) -> World {
        let dir = std::env::temp_dir().join(format!("ultar-svc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("bus.sock");
        let mut auth = TokenIdentity::new();
        // (whoever tells who is in front, and whose account was removed)
        for name in identities
            .iter()
            .chain(&["system.sessiond", "system.accountd"])
        {
            auth = auth.with_token(name, Identity::new(name).unwrap());
        }
        let mut broker =
            Broker::builder(Policy::from_toml_str(policy).unwrap()).listen(&socket, Arc::new(auth));
        for name in programs {
            let who = FixedIdentity::new(Identity::new(name).unwrap());
            broker = broker.listen(&dir.join(format!("{name}.sock")), Arc::new(who));
        }
        let broker = broker.start().unwrap();
        std::fs::write(dir.join("policy.toml"), policy).unwrap();
        World {
            broker: Some(broker),
            socket,
            dir,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The socket of `program` ([`World::with_programs`]).
    pub fn socket_of(&self, program: &str) -> PathBuf {
        self.dir.join(format!("{program}.sock"))
    }

    /// The policy file of this world.
    pub fn policy_file(&self) -> PathBuf {
        self.dir.join("policy.toml")
    }

    /// A sub-directory (created, mode 0700).
    pub fn subdir(&self, name: &str) -> PathBuf {
        let d = self.dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        d
    }

    /// A client with `identity`.
    pub fn client(&self, identity: &str) -> Client {
        connect(&self.socket, identity)
    }

    /// `name` is the person in front (`session.state`), told as the session service does; it
    /// stays so until the next call. The world's
    /// policy lets `system.sessiond` publish the topic (the shipped one does).
    pub fn person_in_front(&self, name: Option<&str>) {
        let state = ultar_bus::messages::session::SessionState {
            user: name.map(str::to_owned),
            signed_in: name.iter().map(|n| (*n).to_owned()).collect(),
        };
        let client = self.client("system.sessiond");
        client.publish(&state).unwrap();
        // (the topic is kept as long as its publisher is on the bus)
        std::mem::forget(client);
    }

    /// The accounts `names` were removed (`account.removed`), told as the account service does.
    /// The world's policy lets `system.accountd` publish the topic (the shipped one does).
    pub fn accounts_removed(&self, names: &[&str]) {
        let removed = ultar_bus::messages::account_local::RemovedAccounts {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        };
        let client = self.client("system.accountd");
        client.publish(&removed).unwrap();
        std::mem::forget(client);
    }

    /// Starts `program` as `identity` with `args` (plus `--bus`, `--token-file` and,
    /// as root, `--allow-root`).
    pub fn spawn(&self, program: &str, identity: &str, args: &[&str]) -> Daemon {
        let token = self.dir.join(format!("{identity}.token"));
        std::fs::write(&token, identity).unwrap();
        std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut cmd = Command::new(program);
        cmd.arg("--bus")
            .arg(&self.socket)
            .arg("--token-file")
            .arg(&token)
            .args(args)
            .stdin(Stdio::null());
        if is_root() {
            cmd.arg("--allow-root");
        }
        Daemon(cmd.spawn().unwrap())
    }

    /// A client as `identity` that told what the mesh tells of itself (`mesh.state`, retained as
    /// long as it is there): the paired devices `ids`, connected, each called like its id.
    pub fn mesh(&self, identity: &str, ids: &[&str]) -> Client {
        use ultar_bus::messages::mesh::{DeviceKind, MeshState, Peer};
        let peer = |id: &&str| Peer {
            id: (*id).to_owned(),
            name: (*id).to_owned(),
            kind: DeviceKind::Desktop,
            capabilities: Vec::new(),
            paired: true,
            reachable: true,
            rights: Vec::new(),
        };
        let client = self.client(identity);
        let state = MeshState {
            enabled: true,
            peers: ids.iter().map(peer).collect(),
            ..MeshState::default()
        };
        client.publish(&state).unwrap();
        client
    }

    /// A stand-in service: `handle` answers every call to `service`.
    pub fn serve(
        &self,
        identity: &str,
        service: &str,
        mut handle: impl FnMut(IncomingRequest) + Send + 'static,
    ) {
        let client = self.client(identity);
        let endpoint = client.register(service).unwrap();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let _keep = client;
            while !stop.load(Ordering::SeqCst) {
                if let Ok(r) = endpoint.recv_timeout(Duration::from_millis(50)) {
                    handle(r);
                }
            }
        });
    }
}

/// Connects to `socket` with `identity` as token.
pub fn connect(socket: &Path, identity: &str) -> Client {
    let options = ClientOptions {
        token: Some(identity.to_owned()),
        ..ClientOptions::named(identity)
    };
    Client::connect(socket, options).unwrap()
}

/// The system dialog's answer to `ask` as the real one gives it (`ultar-dialog-core`): when
/// authorised and `ask` names a subject, a grant bound to that subject's digest, issued now,
/// with a nonce of its own (a counter here; the real dialog takes 128 random bits).
pub fn dialog_answer(
    ask: &ultar_bus::messages::sysdialog::Authenticate,
    result: ultar_bus::messages::sysdialog::AuthResult,
) -> ultar_bus::messages::sysdialog::AuthenticateReply {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let mut nonce = [0u8; 16];
    nonce[..8].copy_from_slice(&NEXT.fetch_add(1, Ordering::SeqCst).to_be_bytes());
    let issued_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    ultar_bus::messages::sysdialog::AuthenticateReply::to(ask, result, nonce, issued_ms)
}

/// What the system dialog is asked about an action of the helper: with an administrator's
/// password, or for the person to allow (`sysdialog.consent`) – read alike, with the same
/// subject, so a stand-in answers both with [`dialog_answer`]. Which one it was says
/// `request.method()`.
pub fn dialog_asked(
    request: &IncomingRequest,
) -> Result<ultar_bus::messages::sysdialog::Authenticate, ultar_bus::BusError> {
    use ultar_bus::messages::sysdialog::{AskConsent, Authenticate};
    request.decode::<Authenticate>().or_else(|_| {
        let ask = request.decode::<AskConsent>()?;
        Ok(Authenticate {
            app_id: ask.app_id,
            app_name: ask.app_name,
            action: ask.subject.text(),
            subject: Some(ask.subject),
        })
    })
}

/// What a stand-in for the model is asked, whole (`llm.complete`) or piece by piece
/// (`llm.complete_stream`, as the helper asks this device's model): a stand-in that sends no
/// pieces answers both alike.
pub fn completion_asked(
    request: &IncomingRequest,
) -> Result<ultar_bus::messages::llm::Complete, ultar_bus::BusError> {
    use ultar_bus::messages::llm::{Complete, CompleteStream};
    request.decode::<Complete>().or_else(|_| {
        let ask = request.decode::<CompleteStream>()?;
        Ok(Complete {
            system: ask.system,
            prompt: ask.prompt,
            max_tokens: ask.max_tokens,
        })
    })
}
