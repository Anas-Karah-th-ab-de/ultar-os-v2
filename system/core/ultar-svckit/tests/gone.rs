//! A value that lives as long as its sender: a service that follows its topic hears the value,
//! and once that the sender is gone – also one that ended without a word. A value that is only
//! kept says nothing then.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::shell::{ShellPerson, ShellWindows};
use ultar_bus::{Broker, Client, ClientOptions, Identity, IncomingRequest, Policy, RawEvent};
use ultar_bus::{TokenIdentity, Topic};
use ultar_service::log::Logger;
use ultar_service::{Lifecycle, Secret, StopCause};
use ultar_svckit::{serve, Bus, CommonArgs, Service};

const POLICY: &str = "[[rule]]\nidentity = \"system.heir\"\nregister = [\"heir\"]\n\
                      subscribe = [\"shell.*\"]\n\
                      [[rule]]\nidentity = \"system.shell\"\npublish = [\"shell.*\"]\n";
const WAIT: Duration = Duration::from_secs(20);

/// Says what it hears.
struct Heir(Sender<String>);

impl Service for Heir {
    fn name(&self) -> &'static str {
        "heir"
    }
    fn subscriptions(&self) -> Vec<&'static str> {
        vec![ShellPerson::TOPIC, ShellWindows::TOPIC]
    }
    fn start(&mut self, _bus: &Bus<'_, Self>) {}
    fn request(&mut self, _request: IncomingRequest, _bus: &Bus<'_, Self>) {}
    fn event(&mut self, event: RawEvent, _bus: &Bus<'_, Self>) {
        let _ = self.0.send(event.topic);
    }
    fn gone(&mut self, topic: &str, _bus: &Bus<'_, Self>) {
        let _ = self.0.send(format!("gone: {topic}"));
    }
}

#[test]
fn a_service_learns_that_the_sender_of_a_living_value_is_gone() {
    let dir = std::env::temp_dir().join(format!("ultar-gone-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let socket = dir.join("bus.sock");
    let known = |auth: TokenIdentity, id: &str| auth.with_token(id, Identity::new(id).unwrap());
    let auth = known(known(TokenIdentity::new(), "system.heir"), "system.shell");
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&socket, Arc::new(auth))
        .start()
        .unwrap();
    let args = CommonArgs {
        bus: socket.clone(),
        log_socket: None,
        token_file: None,
        allow_root: true,
        options: BTreeMap::new(),
    };
    let (life, (tx, heard)) = (Lifecycle::new(), channel());
    let ends = life.clone();
    let runs = std::thread::spawn(move || {
        let token = Secret::from_bytes(b"system.heir".to_vec()).ok();
        serve::run(&args, token, &life, &Logger::discard(), &|| {}, Heir(tx)).is_ok()
    });
    for _ in 0..2 {
        let mut options = ClientOptions::named("shell");
        options.token = Some("system.shell".into());
        let shell = Client::connect(&socket, options).unwrap();
        shell.publish(&ShellPerson { user: None }).unwrap();
        assert_eq!(heard.recv_timeout(WAIT).unwrap(), "shell.person");
        shell.publish(&ShellWindows::of(["files"])).unwrap();
        assert_eq!(heard.recv_timeout(WAIT).unwrap(), "shell.windows");
        shell.close();
        assert_eq!(heard.recv_timeout(WAIT).unwrap(), "gone: shell.windows");
    }
    assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
    ends.request_stop(StopCause::Request);
    assert!(runs.join().unwrap());
    drop(broker);
    let _ = std::fs::remove_dir_all(&dir);
}
