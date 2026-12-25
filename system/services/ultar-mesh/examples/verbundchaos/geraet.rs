//! What stands around `ultar-mesh` on a device: the bus with the image's policy, one socket per
//! identity, and stand-ins that answer by the contracts.

use super::{konto, or, Outcome};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use ultar_bus::messages::account_service::{MeshProof, MeshProofReply};
use ultar_bus::messages::agent::{Answer, Area, Ask, Brain, Step, StepOutcome};
use ultar_bus::messages::launcher::{
    AppStatus, InstanceState, JobEnd, JobRun, JobRunReply, JobStop, JobStopReply, List, ListReply,
    Start, StartReply,
};
use ultar_bus::messages::mesh_dialog::{AskHandoff, HandoffDecision};
use ultar_bus::IncomingRequest;
use ultar_bus::{
    Broker, Call, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy, Text,
};

const POLICY: &str = include_str!("../../../../../rootfs/etc/ultar/bus-policy.toml");
/// Nobody on a real device may say what its clipboard holds – the mesh reads it from the
/// compositor, which a stand-in does not have.
const PROBE: &str = "\n[[rule]]\nidentity = \"system.probe\"\ncall = [\"mesh.clipboard_set\"]\n";
/// Who is on the bus: the mesh, the stand-ins, and the two the script speaks as.
const IDENTITIES: [&str; 8] = [
    "system.mesh",
    "system.launcher",
    "system.agentd",
    "system.sysdialog",
    "system.accountd",
    "system.shell",
    "system.probe",
    "app.files",
];
/// The person here says yes to an offer while this file is there.
pub const TAKES: &str = "nimmt";
/// Percent of the jobs this device refuses, as if no cell could be built.
const REFUSES: &str = "stoert";

/// A client of the device in `dir` as `who`.
pub fn client(dir: &Path, who: &str) -> Outcome<Client> {
    let options = ClientOptions::named(who);
    or(Client::connect(&dir.join("bus").join(who), options), who)
}

/// The jobs that run here, by the mesh's number.
type Running = Arc<Mutex<BTreeMap<u64, Child>>>;

struct Launcher {
    dir: PathBuf,
    running: Running,
}

impl Launcher {
    fn refuses(&self) -> bool {
        let percent = std::fs::read_to_string(self.dir.join(REFUSES)).ok();
        let percent: Option<u8> = percent.and_then(|t| t.trim().parse().ok());
        percent.is_some_and(|p| rand::random::<u8>() % 100 < p)
    }

    /// Runs the job and waits for it on a thread of its own.
    fn job(&self, request: IncomingRequest) {
        let Ok(job) = request.decode::<JobRun>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let mut program = Command::new(self.dir.join("jobs").join(&job.program));
        program.args(&job.args).stdout(Stdio::piped());
        let child = (!self.refuses()).then(|| program.spawn().ok()).flatten();
        let Some(child) = child else {
            let _ = request.fail(ErrorCode::ServiceBusy);
            return;
        };
        let running = self.running.clone();
        std::thread::spawn(move || {
            let _ = request.reply(&finish(child, job.job, &running));
        });
    }

    fn stop(&self, job: u64) -> bool {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        running.get_mut(&job).is_some_and(|c| c.kill().is_ok())
    }

    fn answer(&self, request: IncomingRequest) {
        let method = request.method().to_owned();
        if method == JobRun::METHOD {
            self.job(request);
        } else if method == JobStop::METHOD {
            let _ = request.respond::<JobStop>(|stop| {
                Ok(JobStopReply {
                    stopped: self.stop(stop.job),
                })
            });
        } else if method == List::METHOD {
            let _ = request.reply(&ListReply {
                apps: vec![app("files")],
            });
        } else {
            let _ = request.respond::<Start>(|_| {
                Ok(StartReply {
                    state: InstanceState::Running,
                    pid: 1,
                    already: false,
                    opened: true,
                })
            });
        }
    }
}

/// Waits for the job; one that was stopped says so.
fn finish(mut child: Child, job: u64, running: &Running) -> JobRunReply {
    let mut out = child.stdout.take();
    let table = || running.lock().unwrap_or_else(|e| e.into_inner());
    table().insert(job, child);
    let mut output = String::new();
    if let Some(out) = out.as_mut() {
        let _ = std::io::Read::read_to_string(out, &mut output);
    }
    let ended = table().remove(&job).and_then(|mut c| c.wait().ok());
    let code = ended.and_then(|status| status.code());
    let end = if code.is_some() {
        JobEnd::Exited
    } else {
        JobEnd::Stopped
    };
    JobRunReply { end, code, output }
}

fn app(id: &str) -> AppStatus {
    AppStatus {
        app: id.to_owned(),
        uid: 0,
        profile: String::new(),
        version: String::new(),
        instances: Vec::new(),
        size_bytes: None,
    }
}

/// The helper: does nothing and says what it was asked.
fn helped(ask: Ask) -> Answer {
    let step = Step {
        detail: ask.text,
        ..Step::new("chaos", StepOutcome::Done, Area::default())
    };
    Answer {
        text: Text::key("agent.done"),
        brain: Brain::Minimal,
        steps: vec![step],
    }
}

fn serve(
    dir: &Path,
    who: &str,
    service: &str,
    answer: impl Fn(IncomingRequest) + Send + 'static,
) -> Outcome<()> {
    let client = client(dir, who)?;
    let endpoint = or(client.register(service), service)?;
    std::thread::spawn(move || {
        let _client = client;
        endpoint.run(answer);
    });
    Ok(())
}

/// Bus and stand-ins, until the process is ended.
pub fn run(dir: &Path) -> Outcome<()> {
    let bus = dir.join("bus");
    or(std::fs::create_dir_all(&bus), "bus")?;
    let policy = Policy::from_toml_str(&format!("{POLICY}{PROBE}"));
    let mut broker = Broker::builder(or(policy, "policy")?);
    for who in IDENTITIES {
        let socket = bus.join(who);
        let _ = std::fs::remove_file(&socket);
        let identity = FixedIdentity::new(or(Identity::new(who), who)?);
        broker = broker.listen(&socket, Arc::new(identity));
    }
    let _broker = or(broker.start(), "broker")?;
    let launcher = Launcher {
        dir: dir.to_owned(),
        running: Running::default(),
    };
    let launch = move |r| launcher.answer(r);
    serve(dir, "system.launcher", "launcher", launch)?;
    serve(dir, "system.agentd", "agent", |r| {
        let _ = r.respond::<Ask>(|ask| Ok(helped(ask)));
    })?;
    let takes = dir.join(TAKES);
    serve(dir, "system.sysdialog", "sysdialog", move |r| {
        let accept = takes.exists();
        let _ = r.respond::<AskHandoff>(|_| Ok(HandoffDecision::plain(accept)));
    })?;
    let home = konto::home(dir);
    serve(dir, "system.accountd", "account", move |r| {
        let _ = r.respond::<MeshProof>(|asked| {
            Ok(MeshProofReply {
                proof: konto::sign(&home, &asked.hash).unwrap_or_default(),
            })
        });
    })?;
    println!("bereit");
    loop {
        std::thread::park();
    }
}
