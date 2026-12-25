//! The device that hands out computing jobs: the mesh as a library – node, channels, relay and
//! scheduler as in the service –, driven by lines on a socket.

use super::{konto, or, sag, Outcome};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::DeviceKind;
use ultar_cloud::DeviceHome;
use ultar_mesh::compute::{Job, Outcome as Ran, LOCAL};
use ultar_mesh::device::default_capabilities;
use ultar_mesh::net::{Announcing, Net, NetEvent, PORT};
use ultar_mesh::node::{Config, Effect, Node};
use ultar_mesh::relay::Login;
use ultar_mesh::runtime::Runtime;
use ultar_mesh::secure::Keys;
use ultar_mesh::trust::Trust;

/// Where the device takes commands.
pub const SOCKET: &str = "steuer.sock";
const KIND: DeviceKind = DeviceKind::Server;

struct Rechner {
    rt: Runtime,
    events: Receiver<NetEvent>,
    home: DeviceHome,
    /// The run that goes on: who waits for it, and the ids of its jobs.
    run: Option<(UnixStream, Vec<String>)>,
    _net: Net,
}

fn keys(dir: &Path) -> Outcome<Keys> {
    let file = dir.join("schluessel");
    if let Ok((private, public)) = ultar_svckit::store::load::<(Vec<u8>, Vec<u8>)>(&file) {
        return Ok(Keys { private, public });
    }
    let keys = Keys::generate().ok_or("keys")?;
    let pair = (&keys.private, &keys.public);
    or(ultar_svckit::store::save(&file, &pair), "keys")?;
    Ok(keys)
}

impl Rechner {
    fn new(dir: &Path, name: &str, url: &str) -> Outcome<Rechner> {
        let keys = keys(dir)?;
        let shown = ultar_mesh::binding::publish_key(&dir.join(konto::KEY), &keys.public);
        or(shown, "key")?;
        let config = Config {
            name: name.to_owned(),
            kind: KIND,
            capabilities: default_capabilities(KIND),
            apps: Vec::new(),
            inbox: dir.join("inbox"),
            share: Vec::new(),
            remote_view: false,
        };
        let node = Node::new(config, &keys.public, Trust::open(&dir.join("vertraut")));
        let (tx, events) = channel();
        let bind = SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT));
        let net = Net::start(keys, bind, Some(Announcing::broadcast(PORT)), tx.clone());
        let mut net = or(net, "net")?;
        net.use_relay(Login {
            url: url.to_owned(),
            token: String::new(),
            token_file: Some(dir.join(konto::TOKEN)),
            binding_file: Some(dir.join(konto::BINDING)),
            name: name.to_owned(),
            kind: "server".to_owned(),
        });
        let mut rt = Runtime::new(node, tx);
        rt.set_binding_file(Some(dir.join(konto::BINDING)));
        rt.set_jobs(Some(dir.join("jobs")));
        Ok(Rechner {
            rt,
            events,
            home: konto::home(dir),
            run: None,
            _net: net,
        })
    }

    /// What the runtime leaves to its host: the signature of the device key for a channel.
    fn host(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            if let Effect::Prove { peer, hash } = effect {
                let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                let proof = konto::sign(&self.home, &hex).unwrap_or_default();
                let _ = self.rt.prove(&peer, &hash, &proof);
            }
        }
    }

    fn turn(&mut self) {
        let now = Instant::now();
        while let Ok(event) = self.events.try_recv() {
            let left = self.rt.handle(event, now);
            self.host(left);
        }
        let left = self.rt.tick(now);
        self.host(left);
        if let Some(results) = self.rt.computed() {
            if let Some((mut to, ids)) = self.run.take() {
                let _ = to.write_all(self.lines(&ids, &results).as_bytes());
            }
        }
    }

    fn lines(&self, ids: &[String], results: &[Ran]) -> String {
        let peers = self.rt.node.state().peers;
        let mut names: BTreeMap<String, String> =
            peers.into_iter().map(|p| (p.id, p.name)).collect();
        names.insert(LOCAL.to_owned(), "hier".to_owned());
        let line = |(id, ran): (&String, &Ran)| {
            let by = names.get(&ran.by).unwrap_or(&ran.by);
            let line = serde_json::json!({
                "id": id, "knoten": by, "code": ran.code, "ausgabe": ran.output.trim(),
            });
            format!("{line}\n")
        };
        ids.iter().zip(results).map(line).collect()
    }

    fn id(&self, name: &str) -> Option<String> {
        let peers = self.rt.node.state().peers;
        peers.into_iter().find(|p| p.name == name).map(|p| p.id)
    }

    /// Carries out `line`; `None`: the answer follows when the run is over.
    fn command(&mut self, line: &str, from: &UnixStream) -> Option<String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        Some(match words[..] {
            ["geraete"] => {
                let relayed = self.rt.node.relayed_peers();
                let line = |p| sag::line(p, &relayed) + "\n";
                self.rt.node.state().peers.iter().map(line).collect()
            }
            ["code"] => self.rt.node.pair_begin(Instant::now()).code + "\n",
            ["entkoppeln", name] => match self.id(name) {
                Some(id) => {
                    let (_, effects) = self.rt.node.unpair(&id);
                    let left = self.rt.apply(effects);
                    self.host(left);
                    String::new()
                }
                None => "FEHLER nicht da\n".to_owned(),
            },
            ["verteilt", tag, n, rounds] => {
                let job = |i: usize| Job {
                    id: format!("{tag}-{i}"),
                    program: "arbeit".to_owned(),
                    args: vec![i.to_string(), rounds.to_owned()],
                };
                let jobs: Vec<Job> = (0..n.parse().unwrap_or(0)).map(job).collect();
                let ids = jobs.iter().map(|j| j.id.clone()).collect();
                let Ok(to) = from.try_clone() else {
                    return Some("FEHLER socket\n".to_owned());
                };
                if !self.rt.compute(jobs) {
                    return Some("FEHLER ein Lauf ist schon im Gang\n".to_owned());
                }
                self.run = Some((to, ids));
                return None;
            }
            _ => "FEHLER kein Befehl\n".to_owned(),
        })
    }

    fn take(&mut self, mut from: UnixStream) {
        let mut line = String::new();
        let _ = from.set_nonblocking(false);
        let _ = from.set_read_timeout(Some(Duration::from_secs(1)));
        if BufReader::new(&from).read_line(&mut line).is_ok() {
            if let Some(answer) = self.command(&line, &from) {
                let _ = from.write_all(answer.as_bytes());
            }
        }
    }
}

/// The device, until the process is ended.
pub fn run(dir: &Path, name: &str, url: &str) -> Outcome<()> {
    let mut device = Rechner::new(dir, name, url)?;
    let socket = dir.join(SOCKET);
    let _ = std::fs::remove_file(&socket);
    let listener = or(UnixListener::bind(&socket), SOCKET)?;
    or(listener.set_nonblocking(true), SOCKET)?;
    println!("bereit");
    loop {
        device.turn();
        if let Ok((from, _)) = listener.accept() {
            device.take(from);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One command to the device in `dir`; prints its answer.
pub fn ask(dir: &Path, command: &[&str]) -> Outcome<()> {
    let mut to = or(UnixStream::connect(dir.join(SOCKET)), SOCKET)?;
    let line = command.join(" ") + "\n";
    or(to.write_all(line.as_bytes()), SOCKET)?;
    let mut answer = String::new();
    or(to.read_to_string(&mut answer), SOCKET)?;
    print!("{answer}");
    match answer.strip_prefix("FEHLER ") {
        Some(why) => Err(why.trim().to_owned()),
        None => Ok(()),
    }
}
