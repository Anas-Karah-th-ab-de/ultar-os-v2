use super::*;
use std::sync::{Arc, Mutex};

const DOCK: &str = "8087578600000001";
const DISK: &str = "80875786000000aa";

/// The kernel's rules in small: what is plugged in waits until its id is allowed.
#[derive(Default)]
struct Bench {
    plugged: Vec<(String, String)>,
    allowed: Vec<String>,
    /// Allowed before it was plugged in, by a service that started.
    told: Vec<String>,
    in_use: bool,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Bench>>);

impl Fake {
    fn plug(&self, id: &str, name: &str) {
        self.0
            .lock()
            .unwrap()
            .plugged
            .push((id.into(), name.into()));
    }
    fn pull(&self, id: &str) {
        self.0.lock().unwrap().plugged.retain(|p| p.0 != id);
    }
}

impl Kernel for Fake {
    fn list(&self) -> String {
        let b = self.0.lock().unwrap();
        let mut text = String::from("pcie ask\n");
        for (id, name) in &b.plugged {
            let state = if b.allowed.contains(id) {
                "on"
            } else {
                "waits"
            };
            text += &match own_id(id) {
                true => format!("device {id} {state} 8087:5786 1 {name}\n"),
                false => format!("port {id} {state} \n"),
            };
        }
        text
    }

    fn tell(&self, line: &str) -> std::io::Result<()> {
        let mut b = self.0.lock().unwrap();
        b.told.push(line.trim().to_owned());
        let (what, id) = line.trim().split_once(' ').unwrap();
        if what == "allow" {
            b.allowed.push(id.to_owned());
        } else if b.in_use {
            return Err(std::io::Error::from_raw_os_error(16));
        } else {
            b.allowed.retain(|a| a != id);
        }
        Ok(())
    }
}

fn state_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("devd-external-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn states(e: &External) -> Vec<(String, ExternalState)> {
    e.list().into_iter().map(|d| (d.id, d.state)).collect()
}

#[test]
fn a_device_is_asked_about_once_and_remembered_after_the_yes() {
    let (kernel, dir) = (Fake::default(), state_dir("yes"));
    let mut e = External::with(Box::new(kernel.clone()), &dir);
    assert_eq!(e.look(), Changes::default());
    kernel.plug(DOCK, "Example Dock 14");
    let c = e.look();
    assert!(c.changed && c.withdraw.is_empty());
    let want = ExternalDevice {
        id: DOCK.into(),
        name: "Example Dock 14".into(),
        hardware: Some("8087:5786".into()),
        state: ExternalState::Waiting,
    };
    assert_eq!(c.ask, [want]);
    e.asked(DOCK, 7);
    assert!(e.look().ask.is_empty(), "the question is open");
    assert_eq!(e.answered(8), None);
    assert_eq!(e.answered(7).as_deref(), Some(DOCK));
    e.allow(DOCK).unwrap();
    let c = e.look();
    assert!(c.changed && c.ask.is_empty() && c.withdraw.is_empty());
    assert_eq!(states(&e), [(DOCK.into(), ExternalState::On)]);
    // the next start tells the kernel before anything is plugged in
    let next = Fake::default();
    let e = External::with(Box::new(next.clone()), &dir);
    assert_eq!(next.0.lock().unwrap().told, [format!("allow {DOCK}")]);
    assert_eq!(states(&e), [(DOCK.into(), ExternalState::Known)]);
    assert_eq!(e.list()[0].name, "Example Dock 14");
}

#[test]
fn a_no_holds_until_the_device_is_pulled() {
    let (kernel, dir) = (Fake::default(), state_dir("no"));
    let mut e = External::with(Box::new(kernel.clone()), &dir);
    kernel.plug(DOCK, "");
    assert_eq!(e.look().ask.len(), 1);
    e.asked(DOCK, 1);
    e.answered(1).unwrap();
    assert!(e.look().ask.is_empty() && e.look().ask.is_empty());
    kernel.pull(DOCK);
    assert!(e.look().withdraw.is_empty());
    kernel.plug(DOCK, "");
    assert_eq!(e.look().ask.len(), 1, "plugged in again, asked again");
    // pulled while the question stands: it goes
    e.asked(DOCK, 2);
    kernel.pull(DOCK);
    assert_eq!(e.look().withdraw, [2]);
    // a yes while the screen was locked does not count and is asked again
    kernel.plug(DOCK, "");
    e.asked(DOCK, 3);
    let id = e.answered(3).unwrap();
    e.ask_again(&id);
    assert_eq!(e.look().ask.len(), 1);
    assert!(
        !dir.join(FILE).exists(),
        "nothing was allowed, nothing is kept"
    );
}

#[test]
fn taking_a_yes_back_waits_for_open_files_and_asks_nothing() {
    let (kernel, dir) = (Fake::default(), state_dir("back"));
    let mut e = External::with(Box::new(kernel.clone()), &dir);
    kernel.plug(DISK, "Disk");
    e.look();
    e.allow(DISK).unwrap();
    e.look();
    kernel.0.lock().unwrap().in_use = true;
    let no = e.forbid(DISK).unwrap_err();
    assert_eq!(no.kind, RefusalKind::WrongPhase);
    assert_eq!(no.reason.key, "devd.error.external-in-use");
    assert_eq!(states(&e), [(DISK.into(), ExternalState::On)]);
    kernel.0.lock().unwrap().in_use = false;
    e.forbid(DISK).unwrap();
    assert!(e.look().ask.is_empty(), "the person just said no");
    assert_eq!(states(&e), [(DISK.into(), ExternalState::Waiting)]);
    let again = External::with(Box::new(Fake::default()), &dir);
    assert!(again.list().is_empty(), "forgotten");
    // one that is not plugged in can be forgotten as well; an unknown one cannot be allowed
    e.allow(DISK).unwrap();
    kernel.pull(DISK);
    e.look();
    e.forbid(DISK).unwrap();
    assert!(e.list().is_empty());
    assert_eq!(e.allow(DOCK).unwrap_err().kind, RefusalKind::UnknownDevice);
    assert_eq!(e.forbid(DOCK).unwrap_err().kind, RefusalKind::UnknownDevice);
}

#[test]
fn a_port_is_allowed_only_for_what_is_there_now() {
    let (kernel, dir) = (Fake::default(), state_dir("port"));
    let mut e = External::with(Box::new(kernel.clone()), &dir);
    kernel.plug("00:07.0", "");
    let c = e.look();
    let asked = &c.ask[0];
    assert_eq!((asked.id.as_str(), asked.name.as_str()), ("00:07.0", ""));
    assert_eq!(asked.hardware, None);
    e.allow("00:07.0").unwrap();
    e.look();
    assert_eq!(states(&e), [("00:07.0".into(), ExternalState::On)]);
    assert!(!dir.join(FILE).exists());
}

#[test]
fn a_broken_file_allows_nobody_and_a_full_list_stays_full() {
    let dir = state_dir("full");
    std::fs::create_dir_all(&dir).unwrap();
    for text in [
        "",
        "format = 1\n[[device]]\nid = \"zz\"\n",
        "\u{0}\u{1}",
        "format = \"x\"",
    ] {
        std::fs::write(dir.join(FILE), text).unwrap();
        let kernel = Fake::default();
        let e = External::with(Box::new(kernel.clone()), &dir);
        assert!(
            e.list().is_empty() && kernel.0.lock().unwrap().told.is_empty(),
            "{text:?}"
        );
    }
    let kernel = Fake::default();
    let mut e = External::with(Box::new(kernel.clone()), &dir);
    for n in 1..=MOST + 1 {
        kernel.plug(&format!("{n:016x}"), "");
    }
    e.look();
    let done = (1..=MOST + 1)
        .filter(|n| e.allow(&format!("{n:016x}")).is_ok())
        .count();
    assert_eq!(done, MOST);
}

#[test]
fn the_kernels_lines_are_read_and_nothing_else() {
    let text = "pcie ask\nallowed 0000000000000001\n\
                device 0000000000000001 on 8087:5786 301 A name  with  spaces\n\
                device 0000000000000002 gone 1:1 1 x\ndevice\nport 00:07.0 waits \nlog port 1 waits\n";
    let d = read(text);
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].name, "A name  with  spaces");
    assert_eq!(d[0].hardware.as_deref(), Some("8087:5786"));
    assert_eq!(
        (d[1].id.as_str(), d[1].state),
        ("00:07.0", ExternalState::Waiting)
    );
}
