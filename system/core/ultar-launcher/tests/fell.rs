//! What the person hears when an app ends by itself, with real processes and over the bus: the
//! shell starts it and says which windows there are, the notification service is a stand-in.

mod common;

use common::{World, WAIT};
use rustix::process::{kill_process, Pid, Signal};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::launcher::{Role, Start, ERROR_UNKNOWN_APP};
use ultar_bus::messages::notify::{Body, Post, PostReply, OPEN_APP, SERVICE};
use ultar_bus::messages::shell::{ShellWindows, WindowOf};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::service::{self, Admins};
use ultar_launcher::{follow, Launcher};
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
call = ["notify.post"]
subscribe = ["shell.windows"]

[[rule]]
identity = "system.shell"
publish = ["shell.windows"]
call = ["launcher.start"]

[[rule]]
identity = "system.agentd"
call = ["launcher.start"]

[[rule]]
identity = "system.notifyd"
register = ["notify"]
"#;
/// Longer than the launcher takes to hear the shell, and than it takes to decide.
const HEARD: Duration = Duration::from_millis(2500);

struct Rig {
    world: World,
    launcher: Arc<Launcher>,
    life: Lifecycle,
    threads: Vec<std::thread::JoinHandle<()>>,
    broker: Option<Broker>,
    shell: Client,
    posts: Receiver<Post>,
}

fn connect(world: &World, who: &str) -> Client {
    Client::connect(&world.path(who), ClientOptions::named(who)).unwrap()
}

/// The stand-in for the notification service: what it was asked to show.
fn notifications(world: &World) -> Receiver<Post> {
    let client = connect(world, "notifyd");
    let endpoint = client.register(SERVICE).unwrap();
    let (shown, posts) = mpsc::channel();
    std::thread::spawn(move || {
        let _keep = client;
        while let Ok(request) = endpoint.recv() {
            let _ = shown.send(request.decode::<Post>().unwrap());
            let _ = request.reply(&PostReply { id: 1 });
        }
    });
    posts
}

impl Rig {
    fn new(tag: &str) -> Self {
        let mut world = World::new(tag);
        let mut builder = Broker::builder(Policy::from_toml_str(POLICY).unwrap());
        for who in ["launcher", "shell", "agentd", "notifyd"] {
            let identity = Identity::new(&format!("system.{who}")).unwrap();
            builder = builder.listen(&world.path(who), Arc::new(FixedIdentity::new(identity)));
        }
        let broker = builder.start().unwrap();
        let (shell, posts) = (connect(&world, "shell"), notifications(&world));
        let launcher = world.open_default();
        let life = Lifecycle::new();
        let mut rig = Rig {
            world,
            launcher,
            life,
            threads: Vec::new(),
            broker: Some(broker),
            shell,
            posts,
        };
        rig.serve(|socket, launcher, life| {
            let nobody = Arc::new(Mutex::new(Admins::load(None)));
            service::serve(socket, launcher, nobody, life);
        });
        rig.serve(follow::serve);
        rig
    }

    fn serve(&mut self, work: fn(PathBuf, Arc<Launcher>, Lifecycle)) {
        let (launcher, life) = (Arc::clone(&self.launcher), self.life.clone());
        let socket = self.world.path("launcher");
        self.threads
            .push(std::thread::spawn(move || work(socket, launcher, life)));
    }

    /// The app `id`, which `does` something, is installed and started by the shell: its process.
    fn opens(&self, id: &str, does: &str) -> Result<Pid, BusError> {
        let package = self.world.package_args(id, &[does], "", true);
        self.launcher.install(&package).unwrap();
        let started = start(&self.shell, id)?;
        Ok(Pid::from_raw(started.try_into().unwrap()).unwrap())
    }

    /// The shell says that `app` shows a window, and whether it was asked to close it.
    fn shows(&self, app: &str, closing: bool) {
        let window = WindowOf {
            app,
            minimised: false,
            closing,
        };
        let report = ShellWindows::of_windows(&[window]);
        self.shell.publish(&report).unwrap();
        std::thread::sleep(HEARD);
    }

    /// The next notice: the app, the title, the body.
    fn told(&self) -> [String; 3] {
        let post = self.posts.recv_timeout(WAIT).expect("a notice");
        assert_eq!(post.actions[0].id, OPEN_APP);
        let Body::Localized(why) = post.body else {
            panic!("no text");
        };
        [post.app_id, post.title.key, why.key]
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.life.request_stop(StopCause::Request);
        self.broker = None;
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// `caller` starts `app`; its process id. (Asked again until the launcher is on the bus.)
fn start(caller: &Client, app: &str) -> Result<u32, BusError> {
    let start = Start {
        app: app.into(),
        role: Role::Ui,
        activation_token: None,
        uri: None,
        new_window: false,
    };
    let mut answer = caller.call(&start, WAIT);
    let mut tries = 0;
    while let (Err(BusError::Remote(ErrorCode::UnknownService)), 0..200) = (&answer, tries) {
        std::thread::sleep(Duration::from_millis(50));
        tries += 1;
        answer = caller.call(&start, WAIT);
    }
    answer.map(|reply| reply.pid)
}

fn said(app: &str, title: &str, why: &str) -> [String; 3] {
    let (title, why) = (format!("launcher.fell.{title}"), format!("{why}.why"));
    [app.to_owned(), title, format!("launcher.fell.{why}")]
}

#[test]
fn the_person_hears_of_a_crash_and_not_of_an_app_they_closed() {
    let rig = Rig::new("fell");
    // it falls before it shows anything (perhaps before the launcher could say that it runs)
    let _ = rig.opens("crashy", "crash");
    assert_eq!(rig.told(), said("crashy", "not_opened", "ended"));
    // in use, and gone (its cell is the first process of its own numbers: from outside only
    // `SIGKILL` reaches that)
    let good = rig.opens("good", "run").unwrap();
    rig.shows("good", false);
    kill_process(good, Signal::KILL).unwrap();
    assert_eq!(rig.told(), said("good", "crashed", "crashed"));
    // the person closes the window, and the app falls over it
    let closed = rig.opens("closed", "run").unwrap();
    rig.shows("closed", true);
    kill_process(closed, Signal::KILL).unwrap();
    assert!(rig.posts.recv_timeout(HEARD).is_err(), "it was closed");
}

#[test]
fn a_start_that_is_refused_is_told_to_who_touched_the_icon() {
    let rig = Rig::new("refused");
    let refused = |caller: &Client| match start(caller, "acme.gone") {
        Err(BusError::Remote(ErrorCode::Service(code))) => code,
        other => panic!("{other:?}"),
    };
    // the helper says it itself
    let helper = connect(&rig.world, "agentd");
    assert_eq!(refused(&helper), ERROR_UNKNOWN_APP);
    assert!(rig.posts.recv_timeout(HEARD).is_err());
    assert_eq!(refused(&rig.shell), ERROR_UNKNOWN_APP);
    assert_eq!(rig.told(), said("acme.gone", "not_opened", "not_started"));
}
