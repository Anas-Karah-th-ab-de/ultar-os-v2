//! The call service with a fake line, fake sound devices and a stand-in for the local mesh
//! service that records what the call service asks of it, on a real bus.

use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use base64::Engine;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use ultar_bus::messages::call::{CallState, Snapshot, Ultar, Way};
use ultar_bus::messages::mesh::{Capability, DeviceKind, Done, MeshState, Peer, Right};
use ultar_bus::messages::mesh_calls::{
    CallAudio, CallAudioIn, CallEnd, CallOffer, CallOffered, CallPhase, CallProgress,
};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_call::fake::{FakeAudio, FakeControl, FakeLine, ManualClock};
use ultar_call::mesh_relay::{MeshRelay, Taps};
use ultar_call::mesh_tap::{FakeTap, FakeTapControl, FRAME};
use ultar_call::service::Service;
use ultar_call::session::Session;

pub const WAIT: Duration = Duration::from_secs(10);

/// What the stand-in mesh got asked.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Offer(String, String),
    End(u64),
    Audio(String, u64, u64, i16),
}

#[derive(Default)]
pub struct Log {
    pub asked: Vec<Asked>,
    pub next: u64,
    /// Devices that take an offer (others answer id 0).
    pub takes: Vec<String>,
}

pub struct Rig {
    _broker: Broker,
    pub driver: Client,
    pub app: Client,
    pub line: FakeControl,
    pub log: Arc<Mutex<Log>>,
    pub ultar: FakeTapControl,
    pub cellular: FakeTapControl,
    pub guest: FakeTapControl,
    stop: Arc<AtomicBool>,
    workers: Vec<thread::JoinHandle<()>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for w in self.workers.drain(..) {
            w.join().unwrap();
        }
    }
}

pub fn peer(id: &str, paired: bool, reachable: bool, call_right: bool) -> Peer {
    Peer {
        id: id.into(),
        name: format!("dev-{id}"),
        kind: DeviceKind::Desktop,
        capabilities: vec![Capability::AudioIn, Capability::AudioOut],
        paired,
        reachable,
        rights: if call_right {
            vec![Right::Handoff, Right::Call]
        } else {
            vec![Right::Handoff]
        },
    }
}

pub fn state(peers: Vec<Peer>) -> MeshState {
    MeshState {
        enabled: true,
        id: "phone".into(),
        name: "Phone".into(),
        peers,
    }
}

/// The stand-in mesh service: records what is asked of it and takes the devices of log.takes.
fn stand_in_mesh(
    mesh: Client,
    stop: Arc<AtomicBool>,
    log: Arc<Mutex<Log>>,
) -> thread::JoinHandle<()> {
    let endpoint = mesh.register("mesh").unwrap();
    let (flag, record) = (stop, log);
    thread::spawn(move || {
        // The connection lives as long as the stand-in does (the service ends with it).
        let _mesh = mesh;
        while !flag.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(5)) else {
                continue;
            };
            let record = record.clone();
            match request.method() {
                "call_offer" => {
                    let _ = request.respond::<CallOffer>(|c| {
                        let mut log = record.lock().unwrap();
                        log.asked
                            .push(Asked::Offer(c.device.clone(), c.caller.clone()));
                        if log.takes.contains(&c.device) {
                            log.next += 1;
                            Ok(CallOffered {
                                id: 100 + log.next,
                                device: c.device,
                            })
                        } else {
                            Ok(CallOffered {
                                id: 0,
                                device: String::new(),
                            })
                        }
                    });
                }
                "call_end" => {
                    let _ = request.respond::<CallEnd>(|c| {
                        record.lock().unwrap().asked.push(Asked::End(c.id));
                        Ok(Done { ok: true })
                    });
                }
                "call_audio" => {
                    let _ = request.respond::<CallAudioIn>(|c| {
                        let bytes = B64.decode(&c.pcm).unwrap();
                        assert_eq!(bytes.len(), FRAME * 2, "a frame is exactly 20 ms");
                        let first = i16::from_le_bytes([bytes[0], bytes[1]]);
                        record
                            .lock()
                            .unwrap()
                            .asked
                            .push(Asked::Audio(c.device, c.id, c.seq, first));
                        Ok(Done { ok: true })
                    });
                }
                _ => {}
            }
        }
    })
}

pub fn rig(tag: &str, with_cellular_tap: bool) -> Rig {
    let path = std::env::temp_dir().join(format!("umesh-relay-{}-{tag}.sock", std::process::id()));
    let auth = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&path, auth)
        .start()
        .unwrap();
    let connect = |name: &str| Client::connect(&path, ClientOptions::named(name)).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let mut workers = Vec::new();

    // The stand-in mesh service.
    let log = Arc::new(Mutex::new(Log::default()));
    workers.push(stand_in_mesh(connect("mesh"), stop.clone(), log.clone()));

    // The call service with a fake line and fake sound devices.
    let (fake, line) = FakeLine::new(&[Way::Ultar, Way::Cellular(1)]);
    line.set_ultar(Ultar::Ready, Some("UOS-1111-2222"));
    let session = Session::new(
        vec![Box::new(fake)],
        Box::new(FakeAudio::new(&[
            ultar_bus::messages::call::Output::Earpiece,
        ])),
        Box::new(ManualClock::default()),
    );
    let (ultar_tap, ultar) = FakeTap::new();
    let (cellular_tap, cellular) = FakeTap::new();
    let (guest_tap, guest) = FakeTap::new();
    let taps = Taps {
        ultar: Some(Box::new(ultar_tap)),
        cellular: with_cellular_tap.then(|| Box::new(cellular_tap) as _),
        guest: Some(Box::new(guest_tap)),
    };
    let calld = connect("calld");
    let relay = MeshRelay::new(connect("calld-mesh"), taps);
    let mut service = Service::new(calld, session, Duration::from_millis(5))
        .unwrap()
        .with_mesh_relay(relay);
    let flag = stop.clone();
    workers.push(thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            service.step().unwrap();
        }
    }));

    Rig {
        _broker: broker,
        driver: connect("driver"),
        app: connect("phone-app"),
        line,
        log,
        ultar,
        cellular,
        guest,
        stop,
        workers,
    }
}

/// Waits until `check` holds.
pub fn until(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < WAIT, "timed out: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

impl Rig {
    pub fn asked(&self) -> Vec<Asked> {
        self.log.lock().unwrap().asked.clone()
    }

    pub fn takes(&self, devices: &[&str]) {
        self.log.lock().unwrap().takes = devices.iter().map(|d| (*d).to_owned()).collect();
    }

    pub fn calls(&self) -> CallState {
        self.app.call(&Snapshot, WAIT).unwrap()
    }

    pub fn progress(&self, id: u64, device: &str, phase: CallPhase) {
        let p = CallProgress {
            id,
            device: device.into(),
            phase,
        };
        self.driver.publish(&p).unwrap();
    }

    pub fn offers(&self) -> Vec<(String, String)> {
        self.asked()
            .into_iter()
            .filter_map(|a| match a {
                Asked::Offer(d, c) => Some((d, c)),
                _ => None,
            })
            .collect()
    }

    pub fn ended(&self) -> Vec<u64> {
        self.asked()
            .into_iter()
            .filter_map(|a| match a {
                Asked::End(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    pub fn sent(&self) -> Vec<(String, u64, u64, i16)> {
        self.asked()
            .into_iter()
            .filter_map(|a| match a {
                Asked::Audio(d, id, seq, v) => Some((d, id, seq, v)),
                _ => None,
            })
            .collect()
    }

    pub fn pcm(&self, id: u64, seq: u64, mark: i16) {
        let bytes: Vec<u8> = vec![mark; FRAME]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let a = CallAudio {
            id,
            seq,
            pcm: B64.encode(bytes),
            device: "desk".into(),
        };
        self.driver.publish(&a).unwrap();
    }
}

pub fn ring_ultar(r: &Rig) -> u32 {
    r.line.ring(Way::Ultar, "UOS-5555-6666", Some("Samer"));
    until("the call rings", || r.calls().calls.len() == 1);
    r.calls().calls[0].id
}
