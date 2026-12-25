//! What the others call this device: the name its person gave it (`sharing.device_name`), read at
//! the start and followed while the service runs. Found with two installed devices beside each
//! other (2026-12-25): both were "desktop".

use std::time::Duration;
use ultar_bus::messages::mesh::{MeshState, SetEnabled};
use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
use ultar_bus::{Client, TypedSubscription};
use ultar_svckit::testkit::{free_port, wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.mesh"
register = ["mesh"]
publish = ["mesh.state", "mesh.relay"]
call = ["launcher.list", "settings.get"]
subscribe = ["llm.state", "session.state", "account.removed", "settings.changed", "mesh.viewing"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "system.shell"
call = ["mesh.*"]
subscribe = ["mesh.*"]
"#;

struct Device {
    settings: Client,
    states: TypedSubscription<MeshState>,
    seen: MeshState,
    _shell: Client,
    _daemon: Daemon,
    _world: World,
}

impl Device {
    /// A device whose settings call it `name`, as the image starts it: without `--name`.
    fn new(tag: &str, name: Option<&'static str>, port: u16, peer: Option<u16>) -> Self {
        let who = ["system.mesh", "system.settingsd", "system.shell"];
        let world = World::new(tag, POLICY, &who);
        world.serve("system.settingsd", "settings", move |request| {
            let asked = request.decode::<Get>().map(|get| get.key);
            let known = asked.is_ok_and(|key| key == "sharing.device_name");
            let value = name.filter(|_| known).map(|n| SettingValue::Text(n.into()));
            let _ = request.reply(&GetReply { value });
        });
        let (state, inbox) = (world.subdir("state"), world.subdir("inbox"));
        let (port, peer) = (port.to_string(), peer.map(|p| format!("127.0.0.1:{p}")));
        let mut args = vec!["--state", state.to_str().unwrap()];
        args.extend(["--inbox", inbox.to_str().unwrap(), "--kind", "desktop"]);
        args.extend(["--port", &port, "--announce", "off"]);
        if let Some(peer) = &peer {
            args.extend(["--peer", peer]);
        }
        let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-mesh"), "system.mesh", &args);
        let shell = world.client("system.shell");
        let states = shell.subscribe::<MeshState>().unwrap();
        let on = SetEnabled { enabled: true };
        assert!(wait_until(WAIT, || {
            shell.call(&on, Duration::from_secs(5)).is_ok_and(|d| d.ok)
        }));
        Self {
            settings: world.client("system.settingsd"),
            states,
            seen: MeshState::default(),
            _shell: shell,
            _daemon: daemon,
            _world: world,
        }
    }

    /// Whether this device calls itself `own` and the one beside it `other`, now or soon.
    fn sees(&mut self, own: &str, other: &str) -> bool {
        wait_until(WAIT, || {
            while let Ok(Some(state)) = self.states.try_recv() {
                self.seen = state;
            }
            let peers: Vec<&str> = self.seen.peers.iter().map(|p| p.name.as_str()).collect();
            self.seen.name == own && peers == [other]
        })
    }

    fn change(&self, key: &str, value: &str) {
        let change = Changed {
            key: key.into(),
            value: SettingValue::Text(value.into()),
        };
        self.settings.publish(&change).unwrap();
    }
}

#[test]
fn the_others_see_the_name_the_person_gave_this_device() {
    let (one, two) = (free_port(), free_port());
    let mut a = Device::new("namea", Some("ultar-pruef"), one, None);
    let mut b = Device::new("nameb", Some("wohnzimmer"), two, Some(one));
    assert!(a.sees("ultar-pruef", "wohnzimmer"), "{:?}", a.seen);
    assert!(b.sees("wohnzimmer", "ultar-pruef"), "{:?}", b.seen);
    // another setting is not the name; a new name reaches the devices linked now
    b.change("sharing.networks", "all");
    b.change("sharing.device_name", "kueche");
    assert!(a.sees("ultar-pruef", "kueche"), "{:?}", a.seen);
    assert!(b.sees("kueche", "ultar-pruef"), "{:?}", b.seen);
}

#[test]
fn without_a_name_in_the_settings_it_is_the_kind_of_device() {
    let (one, two) = (free_port(), free_port());
    let mut a = Device::new("namec", None, one, None);
    let mut b = Device::new("named", Some(" "), two, Some(one));
    assert!(a.sees("desktop", "desktop"), "{:?}", a.seen);
    assert!(b.sees("desktop", "desktop"), "{:?}", b.seen);
}
