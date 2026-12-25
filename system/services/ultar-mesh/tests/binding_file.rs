//! This device's own binding while it runs (`src/runtime/own_binding.rs`, OFFEN-PLAN 6.3b): a
//! pairing and a new channel present what the file of the account service holds at that moment,
//! not what was looked at up to two seconds before. No `tick` runs here unless a test says so,
//! so nothing is looked at by the clock.
mod common;
use common::net::{addr, dev, dir, linked, paired, Dev};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, RefusalReason};
use ultar_cloud::DeviceHome;
use ultar_mesh::runtime::BINDING_LOOK;

/// Lets the devices answer each other until `done` holds (at most 20 s).
fn talk(devs: &mut [&mut Dev], what: &str, done: impl Fn(&[&mut Dev]) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(devs) {
        assert!(Instant::now() < end, "timeout: {what}");
        for d in devs.iter_mut() {
            while let Ok(event) = d.rx.try_recv() {
                let left = d.rt.handle(event, Instant::now());
                d.host.extend(left);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A channel from `phone` to `other`.
fn link(phone: &mut Dev, other: &mut Dev) {
    phone.net.connect(addr(other));
    talk(&mut [phone, other], "link", |d| {
        linked(d[0], d[1]) && linked(d[1], d[0])
    });
}

/// `phone` types the code `other` shows.
fn join(phone: &mut Dev, other: &mut Dev) {
    let code = other.rt.node.pair_begin(Instant::now()).code;
    let id = other.rt.node.id().to_owned();
    let (ok, effects) = phone.rt.node.pair_join(&id, &code);
    assert!(ok);
    phone.rt.apply(effects);
    talk(&mut [phone, other], "pairing", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });
}

/// What the account service does for the phone: its statement for the mesh key.
struct Account {
    home: DeviceHome,
    file: PathBuf,
}

impl Account {
    fn new(dir: &Path) -> Self {
        let home = DeviceHome::new(dir.join("phone-device"));
        home.key_store().unwrap();
        Self {
            home,
            file: dir.join("phone.binding"),
        }
    }

    fn write(&self, phone: &Dev) {
        let key = <[u8; 32]>::try_from(phone.keys.public.as_slice()).unwrap();
        let until = ultar_mesh::binding::now() + 30 * 24 * 60 * 60;
        let line = self.home.mesh_binding(&key, until).unwrap().unwrap();
        std::fs::write(&self.file, line).unwrap();
    }
}

/// The phone, whose binding file is the account's, and a PC.
fn phone_and_pc(tag: &str) -> (PathBuf, Account, Dev, Dev) {
    let d = dir(tag);
    let account = Account::new(&d);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    phone.rt.set_binding_file(Some(account.file.clone()));
    let pc = dev(&d, "pc", DeviceKind::Desktop, None);
    (d, account, phone, pc)
}

/// The statement comes while the channel is up, and the person pairs at once: the PC keeps the
/// phone's device key with this pairing. Before, it was presented when the file was looked at
/// next; a phone that left before that and came back without a binding was still taken.
#[test]
fn a_device_paired_right_after_its_sign_in_is_kept_with_its_key() {
    let (d, account, mut phone, mut pc) = phone_and_pc("binding-file");
    link(&mut phone, &mut pc);
    account.write(&phone);
    join(&mut phone, &mut pc);
    let kept = d.join("trust-pc.bound");
    talk(&mut [&mut phone, &mut pc], "binding kept", |_| {
        kept.exists()
    });
    assert!(paired(&pc, &phone) && linked(&phone, &pc), "nothing is cut");

    // it leaves, and comes back without the statement
    let keys = phone.keys.clone();
    phone.rt.set_enabled(false);
    phone.net.stop();
    talk(&mut [&mut pc], "phone gone", |d| {
        d[0].rt.node.state().peers.iter().all(|p| !p.reachable)
    });
    std::fs::remove_file(&account.file).unwrap();
    let mut phone = dev(&d, "phone", DeviceKind::Phone, Some(keys));
    phone.rt.set_binding_file(Some(account.file));
    phone.net.connect(addr(&pc));
    talk(&mut [&mut phone, &mut pc], "refused", |d| {
        let refused = d[1].rt.node.refused_peers();
        refused.iter().any(|r| r.reason == RefusalReason::Withdrawn)
    });
    assert!(!paired(&pc, &phone));
    std::fs::remove_dir_all(d).unwrap();
}

/// The file changed, and the first to see it is a channel to another device: the channels that
/// are up end all the same. Before, the change was taken there without a word, and the PC went on
/// trusting a binding that was withdrawn.
#[test]
fn a_change_seen_by_a_new_channel_ends_the_others() {
    let (d, account, mut phone, mut pc) = phone_and_pc("binding-other");
    account.write(&phone);
    link(&mut phone, &mut pc);
    join(&mut phone, &mut pc);
    let mut tablet = dev(&d, "tablet", DeviceKind::Tablet, None);
    // counter-check: as long as the file stays, another device changes nothing
    link(&mut phone, &mut tablet);
    assert!(linked(&phone, &pc) && linked(&pc, &phone));
    tablet.rt.set_enabled(false);
    talk(&mut [&mut phone], "tablet gone", |d| !linked(d[0], &tablet));

    std::fs::remove_file(&account.file).unwrap();
    let mut other = dev(&d, "other", DeviceKind::Tablet, None);
    link(&mut phone, &mut other);
    assert!(!linked(&phone, &pc), "the PC checks the phone anew");
    assert!(linked(&phone, &other), "the new channel stays");
    talk(&mut [&mut pc], "closed at the PC", |d| {
        !linked(d[0], &phone)
    });
    std::fs::remove_dir_all(d).unwrap();
}

/// A channel that ended because the file changed is gone in the picture of the mesh as well.
/// Before, a device that did not come back was shown as connected until it did.
#[test]
fn a_channel_ended_for_a_new_binding_is_gone_at_once() {
    let (d, account, mut phone, mut pc) = phone_and_pc("binding-gone");
    link(&mut phone, &mut pc);
    join(&mut phone, &mut pc);
    account.write(&phone);
    let left = phone.rt.tick(Instant::now());
    assert!(left.is_empty(), "too early to look: {}", left.len());
    assert!(linked(&phone, &pc));
    phone.rt.tick(Instant::now() + BINDING_LOOK);
    assert!(!linked(&phone, &pc));
    std::fs::remove_dir_all(d).unwrap();
}
