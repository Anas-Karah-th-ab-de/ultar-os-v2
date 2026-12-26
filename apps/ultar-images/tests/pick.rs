//! "Open…" and "Save as…" through the system's picker (OFFEN-PLAN 9.12) – here a stand-in for the
//! launcher on a real broker: the empty window offers a way on, the chosen picture is shown with
//! its folder, and a cut picture that is saved from the question goes on only once it is whole.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::fs::File;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::launcher::{
    Pick, PickReply, SaveBegin, SaveBeginReply, SaveEnd, SaveEndReply,
};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp, Shown};
use ultar_images::app_leave::LeaveCommand;
use ultar_images::crop::Ratio;
use ultar_images::decode;
use ultar_pick::{Picker, Purpose};
use ultar_ui::event::{ActionKind, Key};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
pass_fd  = ["launcher.pick", "launcher.save_begin"]

[[rule]]
identity = "app.images"
call     = ["launcher.pick", "launcher.save_begin", "launcher.save_end"]
pass_fd  = ["launcher.save_begin"]
"#;

/// What the picker was asked for: the purpose and where it starts.
type Asked = Arc<Mutex<Vec<(Purpose, String)>>>;

/// A launcher whose picker hands over what the test chose.
struct Launcher {
    root: Root,
    chosen: Arc<Mutex<Option<PathBuf>>>,
    asked: Asked,
    _client: Client,
    _broker: Broker,
}

fn answer(request: ultar_bus::IncomingRequest, chosen: &Mutex<Option<PathBuf>>, asked: &Asked) {
    let place = chosen.lock().unwrap().clone();
    if request.method().ends_with("save_begin") {
        request.decode::<SaveBegin>().unwrap();
        let copy = File::create_new(place.unwrap().with_extension("part")).unwrap();
        let _ = request.reply_with_fds(&SaveBeginReply { ticket: 1 }, &[copy.as_fd()]);
        return;
    }
    if request.method().ends_with("save_end") {
        let (end, place) = (request.decode::<SaveEnd>().unwrap(), place.unwrap());
        let copy = place.with_extension("part");
        match end.keep {
            true => std::fs::rename(copy, place).unwrap(),
            false => std::fs::remove_file(copy).unwrap(),
        }
        let _ = request.reply(&SaveEndReply { saved: end.keep });
        return;
    }
    let call = request.decode::<Pick>().unwrap();
    asked.lock().unwrap().push((call.purpose, call.start));
    let name = place.as_ref().map(|p| p.file_name().unwrap().to_owned());
    let reply = PickReply {
        name: name.map(|n| n.into_string().unwrap()),
        path: None,
    };
    let _ = match place {
        None => request.reply(&reply),
        Some(path) => {
            let mut open = File::options();
            let new = call.purpose == Purpose::Save;
            let open = open.read(true).write(true).create(new);
            request.reply_with_fds(&reply, &[open.open(path).unwrap().as_fd()])
        }
    };
}

impl Launcher {
    fn new() -> Launcher {
        let root = trip();
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&root.0.join("launcher.sock"), fixed("system.launcher"))
            .listen(&root.0.join("images.sock"), fixed("app.images"))
            .start()
            .unwrap();
        let named = ClientOptions::named("launcher");
        let client = Client::connect(&root.0.join("launcher.sock"), named).unwrap();
        let endpoint = client.register("launcher").unwrap();
        let (chosen, asked) = <(Arc<Mutex<Option<PathBuf>>>, Asked)>::default();
        let (choice, calls) = (chosen.clone(), asked.clone());
        std::thread::spawn(move || endpoint.run(|request| answer(request, &choice, &calls)));
        Launcher {
            root,
            chosen,
            asked,
            _client: client,
            _broker: broker,
        }
    }

    /// The picker hands over `name` of the trip (`None`: the person closes it).
    fn choose(&self, name: Option<&str>) -> PathBuf {
        let path = self.root.0.join(TRIP).join(name.unwrap_or_default());
        *self.chosen.lock().unwrap() = name.map(|_| path.clone());
        path
    }

    fn asked(&self) -> Vec<(Purpose, String)> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }

    fn window(&self, uri: Option<&str>, lang: Lang) -> ImagesApp {
        let mut app = window(&self.root, uri, lang, WIDE);
        let socket = self.root.0.join("images.sock");
        let picker = Picker::connect(Some(&socket), "org.ultar.images");
        app.set_picker(Some(picker)).unwrap();
        app
    }
}

/// Cuts the wide picture down to a square, as the person does.
fn cut_square(app: &mut ImagesApp) {
    key(app, Key::Char('c'));
    let square = Ratio::ALL.iter().position(|r| *r == Ratio::Square);
    let ratios = app.cut_ratios().unwrap();
    act(app, ratios, ActionKind::Selected(square.unwrap()));
    key(app, Key::Enter);
    assert_eq!(size_of(app), (200, 200));
}

#[test]
fn the_empty_window_opens_a_picture_with_its_folder() {
    let launcher = Launcher::new();
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        let mut app = launcher.window(None, lang);
        assert_eq!(app.shown(), &Shown::Nothing);
        // only the way to a picture, no bar (board ImagesEmpty); its keys still do
        assert!(app.button(Command::More).is_none() && app.button(Command::Open).is_some());
        assert!(app.enabled(Command::Open));
        shot(&mut app, &format!("images-leer-{}", lang.code()));
        assert_eq!(shortened(&mut app), [""; 0]);
    }
    let mut app = launcher.window(None, Lang::De);
    launcher.choose(None);
    click(&mut app, Command::Open);
    until(&mut app, "asked", |_| !launcher.asked().is_empty());
    assert_eq!(app.shown(), &Shown::Nothing, "closed without a choice");
    launcher.choose(Some("b.png"));
    click(&mut app, Command::Open);
    until(&mut app, "shown", |app| app.shown() != &Shown::Nothing);
    until(&mut app, "read", |app| app.shown() != &Shown::Loading);
    assert_eq!(size_of(&app), (400, 200));
    let start = "files://media-pictures/".to_owned();
    assert_eq!(launcher.asked(), [(Purpose::File, start)]);
    // the others of its folder are there as soon as the place was found
    until(&mut app, "found", |app| {
        app.position().is_some_and(|p| p.2 == 3)
    });
    assert_eq!(app.position(), Some(("b.png", 2, 3)));
}

/// The question before a cut picture is left: "Save as…" asks for the file, and the next picture
/// is shown only when that file is whole.
#[test]
fn a_cut_picture_saved_from_the_question_goes_on() {
    let launcher = Launcher::new();
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let mut app = launcher.window(Some(B), lang);
        cut_square(&mut app);
        key(&mut app, Key::ArrowRight);
        assert!(app.asks());
        shot(&mut app, &format!("images-verlassen-{}", lang.code()));
        assert_eq!(shortened(&mut app), [""; 0]);
        let answers = [LeaveCommand::Cancel, LeaveCommand::Drop, LeaveCommand::Save];
        let nodes = answers.map(|c| app.answer(c));
        assert_inside(&mut app, &nodes, lang.code());
    }
    let mut app = launcher.window(Some(B), Lang::De);
    cut_square(&mut app);
    key(&mut app, Key::ArrowRight);
    // the picker is closed without a file: the cut is still there, and still unsaved
    launcher.choose(None);
    let save = app.answer(LeaveCommand::Save).unwrap();
    press(&mut app, save);
    until(&mut app, "asked", |_| !launcher.asked().is_empty());
    until(&mut app, "stays", |app| !app.asks());
    assert_eq!(size_of(&app), (200, 200));
    assert!(!app.may_close().unwrap(), "asked again");
    let cancel = app.answer(LeaveCommand::Cancel).unwrap();
    press(&mut app, cancel);
    // with a file it is saved, and then the next picture comes
    let new = launcher.choose(Some("neu.png"));
    key(&mut app, Key::ArrowRight);
    let save = app.answer(LeaveCommand::Save).unwrap();
    press(&mut app, save);
    until(&mut app, "gone on", |app| {
        app.position().is_some_and(|p| p.0 == "c.bmp")
    });
    let saved = decode::decode(&std::fs::read(&new).unwrap()).unwrap();
    assert_eq!((saved.width, saved.height), (200, 200));
    let asked = launcher.asked();
    assert!(asked.iter().all(|(purpose, _)| *purpose == Purpose::Save));
    assert!(asked[0].1.contains("b%20"), "a name of its own: {asked:?}");
    assert!(app.may_close().unwrap());
}
