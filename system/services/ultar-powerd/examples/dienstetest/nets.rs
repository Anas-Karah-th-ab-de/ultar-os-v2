//! `--nets`: the person's rules for networks and apps (OFFEN-PLAN 8.2b, N5 and N6) through the
//! network service on the Ultar kernel, with two cables that are played outside
//! (`tools/kern-test/regeln-e2e.py`): behind `eth0` everything answers `a`, behind `eth1` `b`, and
//! each has a name server of its own. What a program reaches is asked by programs of the test under
//! an app's user id; what went over which cable the script looks at.

use crate::setup::Run;
use crate::{rechte, wait};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use ultar_bus::messages::net::{
    AppNetworks, AppRule, AppRules, LinkState, NetOutcome, NetState, NetworkId, NetworkRole,
    NetworkRule, NetworkTrust, Rules, SetAppRule, SetRule,
};
use ultar_bus::Client;

const CALL: Duration = Duration::from_secs(30);
/// Somebody on the internet: both networks answer in its name.
const FAR: &str = "203.0.113.9:80";
/// Known to both name servers, with another address each.
const NAME: &str = "wo.example";
/// Known to the name server of `eth0` alone.
const ONLY_A: &str = "nur-a.example";
/// Known to the name server of `eth1` alone.
const INNER: &str = "wiki.firma.example";
const APP: u32 = 20_003;
const OTHER: u32 = 20_004;

/// `--ask <tcp|name> <what>` (this program again, as an app): prints one word.
pub fn ask(kind: &str, what: &str) -> String {
    let answer = match kind {
        "tcp" => letter(what),
        _ => address_of(what),
    };
    answer.unwrap_or_else(|e| match e.raw_os_error() {
        Some(n) => format!("errno {n}"),
        None => format!("{:?}", e.kind()),
    })
}

fn letter(to: &str) -> std::io::Result<String> {
    let to: SocketAddr = to.parse().map_err(std::io::Error::other)?;
    let mut s = TcpStream::connect_timeout(&to, Duration::from_secs(5))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.write_all(b"?")?;
    let mut one = [0; 1];
    s.read_exact(&mut one)?;
    Ok(char::from(one[0]).to_string())
}

/// The address of `name` as the device's name service says it.
fn address_of(name: &str) -> std::io::Result<String> {
    let s = UdpSocket::bind("0.0.0.0:0")?;
    s.set_read_timeout(Some(Duration::from_secs(6)))?;
    let mut q = b"\x4e\x5a\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00".to_vec();
    for part in name.split('.') {
        q.push(part.len() as u8);
        q.extend_from_slice(part.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    s.send_to(&q, "127.0.0.53:53")?;
    let mut buf = [0; 512];
    let n = s.recv(&mut buf)?;
    let a = &buf[..n];
    if a[..2] != q[..2] || a[7] == 0 {
        return Ok(format!("kein Name {}", a[3] & 15));
    }
    let ip = &a[n - 4..];
    Ok(format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]))
}

struct Desk<'a> {
    run: &'a Run,
    settings: Client,
}

impl Desk<'_> {
    /// Asks as the user `uid` until the answer is `want`.
    fn sees(&self, what: &str, uid: u32, ask: [&str; 2], want: &str) -> Result<(), String> {
        let mut last = String::new();
        let program = self.run.bin.join("dienstetest");
        wait(what, || {
            let mut child = Command::new(&program);
            let out = child.arg("--ask").args(ask).uid(uid).gid(uid).output();
            last = out.map_or_else(
                |e| e.to_string(),
                |o| String::from_utf8_lossy(&o.stdout).trim().to_owned(),
            );
            (last == want).then_some(())
        })
        .map_err(|e| format!("{e}: {last}, not {want}"))?;
        println!("REGELN: ok {what}: {want}");
        Ok(())
    }

    fn rule(&self, rule: NetworkRule) -> Result<(), String> {
        let set = SetRule { rule };
        let reply = self.settings.call(&set, CALL).map_err(|e| e.to_string())?;
        (reply.outcome == NetOutcome::Done)
            .then_some(())
            .ok_or(format!("{set:?}: {:?}", reply.outcome))
    }

    fn app(&self, app: &str, networks: AppNetworks) -> Result<NetOutcome, String> {
        let rule = AppRule {
            app: app.into(),
            networks,
        };
        let reply = self.settings.call(&SetAppRule { rule }, CALL);
        reply.map(|r| r.outcome).map_err(|e| e.to_string())
    }

    /// Both cables have an address.
    fn connected(&self) -> Result<(), String> {
        wait("two cables with an address", || {
            let sub = self.settings.subscribe::<NetState>().ok()?;
            std::thread::sleep(Duration::from_millis(300));
            let mut last = None;
            while let Ok(Some(s)) = sub.try_recv() {
                last = Some(s);
            }
            let up = |l: &&ultar_bus::messages::net::NetLink| l.state == LinkState::Connected;
            (last?.ethernet.iter().filter(up).count() == 2).then_some(())
        })
    }
}

fn second() -> NetworkId {
    NetworkId::Wired("eth1".into())
}

/// The first cable with this role.
fn first(role: NetworkRole) -> NetworkRule {
    NetworkRule {
        role,
        ..NetworkRule::automatic(NetworkId::Wired("eth0".into()))
    }
}

/// The kernel's file says `line` (or does not).
fn kernel(line: &str, there: bool) -> Result<(), String> {
    let what = format!("the kernel's line \"{line}\": {there}");
    wait(&what, || {
        let text =
            std::fs::read_to_string(std::path::Path::new("/").join("proc/ultar/firewall")).ok()?;
        (text.lines().any(|l| l.trim() == line) == there).then_some(())
    })?;
    println!("REGELN: ok {what}");
    Ok(())
}

/// Role, trust and names of a network.
fn networks(desk: &Desk<'_>) -> Result<(), String> {
    let automatic = || NetworkRule::automatic(second());
    let names = NetworkRule {
        domains: vec!["*.Firma.example".into()],
        ..automatic()
    };
    desk.rule(names.clone())?;
    desk.sees(
        "the company's name",
        OTHER,
        ["name", INNER],
        "198.51.100.30",
    )?;
    desk.sees("any other name", OTHER, ["name", NAME], "192.0.2.77")?;
    desk.rule(NetworkRule {
        trust: NetworkTrust::Public,
        ..names.clone()
    })?;
    kernel("karte eth1 zu", true)?;
    desk.rule(NetworkRule {
        role: NetworkRole::Internet,
        ..names.clone()
    })?;
    kernel("karte eth1 zu", false)?;
    desk.sees("the main network", OTHER, ["tcp", FAR], "b")?;
    desk.rule(names)?;
    desk.sees("the first cable again", OTHER, ["tcp", FAR], "a")?;
    desk.rule(first(NetworkRole::LocalOnly))?;
    desk.sees(
        "a network for its own devices only",
        OTHER,
        ["tcp", FAR],
        "b",
    )?;
    desk.sees("its own devices", OTHER, ["tcp", "192.0.2.9:80"], "a")?;
    desk.rule(first(NetworkRole::Auto))?;
    desk.sees("a way out again", OTHER, ["tcp", FAR], "a")?;
    let kept = desk
        .settings
        .call(&Rules {}, CALL)
        .map_err(|e| e.to_string())?;
    match kept.rules.as_slice() {
        [r] if r.domains == ["firma.example"] => Ok(()),
        other => Err(format!("rules kept: {other:?}")),
    }
}

/// An app and its networks.
fn apps(desk: &Desk<'_>) -> Result<(), String> {
    // the internet over the first cable for certain (equals would share it)
    desk.rule(first(NetworkRole::Internet))?;
    if desk.app("niemand", AppNetworks::Blocked)? != NetOutcome::NoDevice {
        return Err("a rule for an app that is not installed".into());
    }
    let set = |networks| match desk.app("photos", networks)? {
        NetOutcome::Done => Ok(()),
        other => Err(format!("the rule of the app: {other:?}")),
    };
    set(AppNetworks::Only(vec![second()]))?;
    desk.sees("the app in its network", APP, ["tcp", FAR], "b")?;
    desk.sees("and its names there", APP, ["name", NAME], "198.51.100.77")?;
    desk.sees("another app as before", OTHER, ["tcp", FAR], "a")?;
    desk.sees("another app's names", OTHER, ["name", NAME], "192.0.2.77")?;
    let list = desk
        .settings
        .call(&AppRules {}, CALL)
        .map_err(|e| e.to_string())?;
    if !list.enforced || list.rules.len() != 1 {
        return Err(format!("app rules: {list:?}"));
    }
    set(AppNetworks::Blocked)?;
    kernel(&format!("nutzer {APP} aus"), true)?;
    desk.sees("an app without a network", APP, ["tcp", FAR], "errno 101")?;
    desk.sees("not even a name", APP, ["name", NAME], "errno 101")?;
    // its network carries the internet: everybody may ask both servers, it only its own
    set(AppNetworks::Only(vec![second()]))?;
    desk.rule(first(NetworkRole::Backup))?;
    desk.sees(
        "the other cable carries the internet",
        OTHER,
        ["tcp", FAR],
        "b",
    )?;
    desk.sees(
        "the app's names stay in its network",
        APP,
        ["name", ONLY_A],
        "kein Name 3",
    )?;
    // (said, not left to the choice: of two equal networks either may carry the internet)
    set(AppNetworks::Any)?;
    desk.rule(first(NetworkRole::Internet))?;
    desk.sees("the app as before", APP, ["name", NAME], "192.0.2.77")?;
    desk.rule(first(NetworkRole::Auto))
}

/// The checks.
pub fn check(run: &Run, admin: &Client) -> Result<(), String> {
    let dir = run.at("run/launcher");
    let e = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(&dir).map_err(e)?;
    let list = format!("{APP} = \"photos\"\n{OTHER} = \"notes\"\n");
    std::fs::write(dir.join("app-ids.toml"), list).map_err(e)?;
    let settings = run.client("app.settings")?;
    let desk = Desk { run, settings };
    desk.connected()?;
    desk.sees("without a rule", APP, ["tcp", FAR], "a")?;
    networks(&desk)?;
    apps(&desk)?;
    // nothing left to ask apart: the name service is gone, the servers are the network's own
    desk.rule(NetworkRule::automatic(second()))?;
    let own = wait("resolv.conf with the network's own server", || {
        let text = std::fs::read_to_string(run.at("run/net/resolv.conf")).ok()?;
        (text.contains("192.0.2.1") && !text.contains("127.0.0.53")).then_some(text)
    })?;
    println!("REGELN: ok {}", own.trim().replace('\n', ", "));
    rechte::now(admin)
}
