//! Files of the person for an app without a bus (`src/files`, OFFEN-PLAN 9.6d): a program that
//! speaks D-Bus by hand, the cell's bus with the file chooser portal, and a stand-in for the
//! launcher behind the channel (the real one: `ultar-launcher` `tests/handover_cell.rs`).

mod common;

use common::launcher::{Choice, Launcher};
use common::Harness;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::cellfiles::{send_ahead, Ask, ARRIVES, CHANNEL_ENV};
use ultar_bus::messages::filepick::Purpose;
use ultar_wayland::files::wire::{field, Msg, Reader, Writer, CALL, ERROR, RETURN, SIGNAL};
use ultar_wayland::files::Files;

const WAIT: Duration = Duration::from_secs(10);
const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";

struct Scene {
    dir: PathBuf,
    files: Option<Files>,
    asked: Arc<Mutex<Vec<Ask>>>,
}

impl Scene {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("uwl-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["home", "run", "person"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let asked = Arc::default();
        let files = None;
        Self { dir, files, asked }
    }

    fn serve(mut self, choice: Choice, saves: bool) -> Self {
        let (launcher, bridge) = Launcher::start(vec![choice], saves);
        self.asked = launcher.asked;
        self.files = Files::with(bridge, &self.dir.join("run"), &self.dir.join("home"), false);
        assert!(self.files.is_some());
        self
    }

    fn person(&self, name: &str, text: &str) -> PathBuf {
        let path = self.dir.join("person").join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn program(&self) -> Program {
        Program::connect(&self.dir.join("run/bus"))
    }

    fn unsaved(&self) -> Vec<String> {
        let folder = std::fs::read_dir(self.dir.join("home/Ultar-unsaved"));
        let entries = folder.into_iter().flatten().flatten();
        entries
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect()
    }
}

/// A program on the cell's bus.
struct Program {
    stream: UnixStream,
    input: Vec<u8>,
    serial: u32,
    name: String,
}

impl Program {
    fn connect(socket: &Path) -> Self {
        let mut stream = UnixStream::connect(socket).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        // as GDBus greets
        let greeting = [
            ("\0AUTH\r\n", "REJECTED"),
            ("AUTH EXTERNAL 30\r\n", "OK "),
            ("NEGOTIATE_UNIX_FD\r\n", "ERROR"),
        ];
        for (say, hear) in greeting {
            stream.write_all(say.as_bytes()).unwrap();
            let mut line = Vec::new();
            while !line.ends_with(b"\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                line.push(byte[0]);
            }
            assert!(line.starts_with(hear.as_bytes()), "{say}");
        }
        stream.write_all(b"BEGIN\r\n").unwrap();
        let (input, name) = (Vec::new(), String::new());
        let mut program = Self {
            stream,
            input,
            serial: 0,
            name,
        };
        let bus = "org.freedesktop.DBus";
        let hello = program.call(bus, ["/", bus, "Hello"], "", Writer::default());
        program.name = Reader::new(&hello.body).text().unwrap().to_owned();
        program
    }

    fn next(&mut self) -> Msg {
        loop {
            if let Some((msg, used)) = Msg::parse(&self.input).unwrap() {
                self.input.drain(..used);
                return msg;
            }
            let mut buffer = [0; 4096];
            let n = self.stream.read(&mut buffer).unwrap();
            assert!(n > 0, "the bus closed the connection");
            self.input.extend_from_slice(&buffer[..n]);
        }
    }

    fn send(&mut self, to: &str, what: [&str; 3], sig: &str, body: Writer) -> u32 {
        let [path, interface, member] = what;
        self.serial += 1;
        let mut msg = Msg::signal("", to, path, interface, member).body(sig, body);
        (msg.kind, msg.flags, msg.serial) = (CALL, 0, self.serial);
        self.stream.write_all(&msg.bytes()).unwrap();
        self.serial
    }

    fn call(&mut self, to: &str, what: [&str; 3], sig: &str, body: Writer) -> Msg {
        let serial = self.send(to, what, sig, body);
        loop {
            let msg = self.next();
            if msg.reply_to == serial {
                return msg;
            }
        }
    }

    /// Asks the chooser; the end of the request: its code and the path of the file.
    fn choose(
        &mut self,
        member: &str,
        name: Option<&str>,
        directory: bool,
    ) -> (u32, Option<PathBuf>) {
        let wish = if directory { "directory" } else { "modal" };
        let handle = self.ask(member, name, wish);
        let (code, paths) = self.chosen(&handle);
        (code, paths.into_iter().next())
    }

    /// The handle of its next request.
    fn handle(&self) -> String {
        let own = self.name.trim_start_matches(':').replace('.', "_");
        format!("{OBJECT}/request/{own}/t1")
    }

    /// Asks the bus for the signals of its next request.
    fn listen(&mut self) {
        let (bus, handle) = ("org.freedesktop.DBus", self.handle());
        let from = "type='signal',interface='org.freedesktop.portal.Request',member='Response'";
        let rule = Writer::default().text(&format!("{from},path='{handle}'"));
        let answer = self.call(bus, ["/", bus, "AddMatch"], "s", rule);
        assert_eq!(answer.kind, RETURN);
    }

    /// Asks the chooser with the option `wish` set, as GTK does: it listens first. The request's
    /// handle.
    fn ask(&mut self, member: &str, name: Option<&str>, wish: &str) -> String {
        self.listen();
        self.question(member, name, wish)
    }

    fn question(&mut self, member: &str, name: Option<&str>, wish: &str) -> String {
        let body = Writer::default().text("").text("Open").array(8, |w| {
            let w = w.entry().text("handle_token").signature("s").text("t1");
            let w = w.entry().text(wish).signature("b").u32(1);
            match name {
                Some(name) => w.entry().text("current_name").signature("s").text(name),
                None => w,
            }
        });
        let answer = self.call(DESKTOP, [OBJECT, CHOOSER, member], "ssa{sv}", body);
        assert_eq!(answer.kind, RETURN);
        let handle = Reader::new(&answer.body).text().unwrap().to_owned();
        assert_eq!(handle, self.handle());
        handle
    }

    /// The end of the request `handle`: its code and the paths of the files.
    fn chosen(&mut self, handle: &str) -> (u32, Vec<PathBuf>) {
        let end = self.next();
        assert_eq!((end.kind, end.get(field::MEMBER)), (SIGNAL, "Response"));
        assert_eq!(end.get(field::PATH), handle);
        assert_eq!(end.get(field::SENDER), ":1.0");
        let code = Reader::new(&end.body).u32().unwrap();
        let raw = String::from_utf8_lossy(&end.body).into_owned();
        assert!(raw.contains("uris"), "GTK reads the list without looking");
        let uris = raw.split("file://").skip(1);
        let paths = uris.map(|u| u.split('\0').next().unwrap().replace("%20", " "));
        (code, paths.map(PathBuf::from).collect())
    }
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !ok() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn a_program_opens_the_chosen_file_and_what_it_saves_reaches_it() {
    let scene = Scene::new("open");
    let person = scene.person("Mein Brief.txt", "dear reader");
    let mut scene = scene.serve(Choice::File(person.clone(), true), true);
    let mut program = scene.program();
    let (code, path) = program.choose("OpenFile", None, false);
    let path = path.unwrap();
    assert_eq!(code, 0);
    assert!(
        path.starts_with(scene.dir.join("home/.ultar-files")),
        "{path:?}"
    );
    assert_eq!(path.file_name(), person.file_name());
    assert_eq!(text(&path), "dear reader");
    // saved in place, and as most editors do: a new file moved onto the old name
    std::fs::write(&path, "second").unwrap();
    until("the first save", || text(&person) == "second");
    let new = path.with_extension("tmp");
    std::fs::write(&new, "third").unwrap();
    std::fs::rename(&new, &path).unwrap();
    until("the second save", || text(&person) == "third");
    // the last save, right before the program ends
    std::fs::write(&path, "fourth").unwrap();
    scene.files.take().unwrap().finish(false);
    assert_eq!(text(&person), "fourth");
    assert!(
        !scene.dir.join("home/.ultar-files").exists(),
        "the copies are gone"
    );
    assert!(scene.unsaved().is_empty());
}

#[test]
fn save_as_gives_a_place_whose_content_reaches_the_new_file() {
    let scene = Scene::new("save");
    let person = scene.dir.join("person/Neu.txt");
    let mut scene = scene.serve(Choice::File(person.clone(), true), true);
    let (code, path) = scene.program().choose("SaveFile", Some("a/Neu.txt"), false);
    assert_eq!(code, 0);
    let path = path.unwrap();
    assert!(!path.exists(), "the program makes the file itself");
    let first = scene.asked.lock().unwrap()[0].clone();
    let (id, purpose, name) = (1, Purpose::Save, "a_Neu.txt".to_owned());
    assert_eq!(first, Ask::Pick { id, purpose, name });
    std::fs::write(&path, "new").unwrap();
    scene.files.take().unwrap().finish(false);
    assert_eq!(text(&person), "new");
}

#[test]
fn a_file_only_to_read_cannot_be_saved_and_the_program_sees_that() {
    let scene = Scene::new("readonly");
    let person = scene.person("fest.txt", "fixed");
    let mut scene = scene.serve(Choice::File(person.clone(), false), true);
    let path = scene.program().choose("OpenFile", None, false).1.unwrap();
    assert_eq!(text(&path), "fixed");
    let mode = |p: &Path| std::os::unix::fs::MetadataExt::mode(&p.metadata().unwrap()) & 0o777;
    assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o400, 0o500));
    scene.files.take().unwrap().finish(false);
    assert_eq!(scene.asked.lock().unwrap().len(), 1, "no save was tried");
    assert!(!scene.dir.join("home/.ultar-files").exists());
}

#[test]
fn content_that_cannot_be_saved_is_kept_and_never_lost() {
    let scene = Scene::new("lost");
    let person = scene.person("a.txt", "old");
    let mut scene = scene.serve(Choice::File(person.clone(), true), false);
    let path = scene.program().choose("OpenFile", None, false).1.unwrap();
    std::fs::write(&path, "work of an hour").unwrap();
    scene.files.take().unwrap().finish(false);
    assert_eq!(text(&person), "old");
    assert_eq!(scene.unsaved(), ["work of an hour"]);
    // and what a run left that was ended hard, but not a copy that was saved
    let left = scene.dir.join("home/.ultar-files/1");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("b.txt"), "left behind").unwrap();
    let mut scene = scene.serve(Choice::Nothing, true);
    scene.files.take().unwrap().finish(false);
    let mut unsaved = scene.unsaved();
    unsaved.sort();
    assert_eq!(unsaved, ["left behind", "work of an hour"]);
}

/// A full disk takes no new folder; here something is in its place.
#[test]
fn content_that_can_be_put_nowhere_stays_where_it_is() {
    let scene = Scene::new("full");
    let person = scene.person("a.txt", "old");
    let place = scene.dir.join("home/Ultar-unsaved");
    std::fs::write(&place, "").unwrap();
    let mut scene = scene.serve(Choice::File(person.clone(), true), false);
    let path = scene.program().choose("OpenFile", None, false).1.unwrap();
    std::fs::write(&path, "work of an hour").unwrap();
    scene.files.take().unwrap().finish(false);
    assert_eq!([text(&person), text(&path)], ["old", "work of an hour"]);
    // the next run gets files all the same, and does not take that one's place
    let mut scene = scene.serve(Choice::File(person, true), true);
    let next = scene.program().choose("OpenFile", None, false).1.unwrap();
    assert_eq!([text(&next), text(&path)], ["old", "work of an hour"]);
    scene.files.take().unwrap().finish(false);
    std::fs::remove_file(&place).unwrap();
    let mut scene = scene.serve(Choice::Nothing, true);
    scene.files.take().unwrap().finish(false);
    assert_eq!(scene.unsaved(), ["work of an hour"]);
}

#[test]
fn cancelled_refused_and_folders_give_nothing() {
    for (tag, choice, want) in [
        ("cancel", Choice::Nothing, 1),
        ("refuse", Choice::Refuse, 2),
    ] {
        let scene = Scene::new(tag).serve(choice, true);
        assert_eq!(
            scene.program().choose("OpenFile", None, false),
            (want, None)
        );
        // a folder is never handed over: the launcher is not even asked
        assert_eq!(scene.program().choose("OpenFile", None, true), (2, None));
        assert_eq!(scene.asked.lock().unwrap().len(), 1);
    }
}

/// Qt listens to a request only once it has heard of it: an answer that is there at once waits for
/// that. A program that never says it listens (it sorts its signals itself) gets it as well.
#[test]
fn an_answer_waits_until_the_program_listens() {
    let scene = Scene::new("late").serve(Choice::Refuse, true);
    let mut qt = scene.program();
    let handle = qt.question("OpenFile", None, "modal");
    until("the launcher's answer", || {
        scene.asked.lock().unwrap().len() == 1
    });
    let soon = Some(Duration::from_millis(500));
    qt.stream.set_read_timeout(soon).unwrap();
    let early = qt.stream.read(&mut [0; 64]);
    assert!(early.is_err(), "it came before the program listened");
    qt.stream.set_read_timeout(Some(WAIT)).unwrap();
    qt.listen();
    assert_eq!(qt.chosen(&handle).0, 2);
    let mut other = scene.program();
    let handle = other.question("OpenFile", None, "modal");
    assert_eq!(other.chosen(&handle).0, 2);
}

#[test]
fn the_programs_of_the_cell_find_each_other_and_no_other_portal() {
    let scene = Scene::new("names").serve(Choice::Nothing, true);
    let (mut first, mut second) = (scene.program(), scene.program());
    let bus = "org.freedesktop.DBus";
    let request = |p: &mut Program| {
        let body = Writer::default().text("org.example.App").u32(4);
        let answer = p.call(bus, ["/", bus, "RequestName"], "su", body);
        Reader::new(&answer.body).u32().unwrap()
    };
    assert_eq!((request(&mut first), request(&mut second)), (1, 3));
    // a call of the second reaches the first, and its answer comes back
    let open = ["/a", "org.example", "Open"];
    let serial = second.send("org.example.App", open, "s", Writer::default().text("x"));
    let call = loop {
        let msg = first.next();
        if msg.kind == CALL {
            break msg;
        }
    };
    assert_eq!(call.get(field::SENDER), second.name);
    let mut answer = call.answer("").body("s", Writer::default().text("y"));
    answer.serial = 99;
    first.stream.write_all(&answer.bytes()).unwrap();
    let back = loop {
        let msg = second.next();
        if msg.reply_to == serial {
            break msg;
        }
    };
    assert_eq!(back.get(field::SENDER), first.name);
    // the first ends: its name is free
    drop(first);
    until("the name is free", || request(&mut second) != 3);
    let version = |p: &mut Program, of: &str| {
        let body = Writer::default().text(of).text("version");
        let what = [
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.DBus.Properties",
            "Get",
        ];
        p.call(DESKTOP, what, "ss", body).kind
    };
    assert_eq!(version(&mut second, CHOOSER), RETURN);
    assert_eq!(
        version(&mut second, "org.freedesktop.portal.OpenURI"),
        ERROR
    );
    let other = "org.freedesktop.Notifications";
    let gone = second.call(other, ["/", "x.y", "Z"], "", Writer::default());
    assert_eq!(gone.kind, ERROR);
}

#[test]
fn several_files_come_together_each_under_its_own_name() {
    let scene = Scene::new("several");
    let names = ["a b.txt", "same.txt", "c.txt"];
    let mut people: Vec<PathBuf> = names.iter().map(|n| scene.person(n, n)).collect();
    // two files of the same name from different folders
    let other = scene.dir.join("person/other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("same.txt"), "the other one").unwrap();
    people.push(other.join("same.txt"));
    let scene = scene.serve(Choice::Files(people), true);
    let mut program = scene.program();
    let handle = program.ask("OpenFile", None, "multiple");
    let (code, paths) = program.chosen(&handle);
    let texts: Vec<String> = paths.iter().map(|p| text(p)).collect();
    assert_eq!(code, 0);
    assert_eq!(texts, ["a b.txt", "same.txt", "c.txt", "the other one"]);
    assert_eq!(paths[1].file_name(), paths[3].file_name());
    // one file is asked for as one
    let _ = program.ask("OpenFile", None, "modal");
    until("the question", || scene.asked.lock().unwrap().len() == 2);
    let purposes: Vec<Purpose> = (scene.asked.lock().unwrap().iter())
        .filter_map(|ask| match ask {
            Ask::Pick { purpose, .. } => Some(*purpose),
            _ => None,
        })
        .collect();
    assert_eq!(purposes, [Purpose::Several, Purpose::Edit]);
}

#[test]
fn nothing_of_several_is_chosen() {
    let scene = Scene::new("several-none").serve(Choice::Nothing, true);
    let mut program = scene.program();
    let handle = program.ask("OpenFile", None, "multiple");
    assert_eq!(program.chosen(&handle), (1, Vec::new()));
}

/// A file with `text` at both ends and `size` bytes in all.
fn big(path: &Path, size: u64, text: &[u8]) {
    use std::os::unix::fs::FileExt;
    let file = File::create(path).unwrap();
    file.set_len(size).unwrap();
    file.write_all_at(text, 0).unwrap();
    file.write_all_at(text, size - text.len() as u64).unwrap();
}

/// More than a gigabyte (the bound there was before), and the program's bus answers while the
/// copy is made.
#[test]
fn a_file_of_more_than_a_gigabyte_arrives_whole_and_holds_nothing_up() {
    use std::os::unix::fs::FileExt;
    let scene = Scene::new("big");
    let (person, size) = (scene.dir.join("person/Film.mkv"), (1 << 30) + 4097);
    big(&person, size, b"both ends");
    let scene = scene.serve(Choice::File(person, false), true);
    let mut program = scene.program();
    let handle = program.ask("OpenFile", None, "modal");
    let bus = "org.freedesktop.DBus";
    let begin = Instant::now();
    let id = program.call(bus, ["/", bus, "GetId"], "", Writer::default());
    assert_eq!(id.kind, RETURN);
    assert!(begin.elapsed() < Duration::from_secs(1), "the bus waits");
    program.stream.set_read_timeout(Some(6 * WAIT)).unwrap();
    let (code, paths) = program.chosen(&handle);
    let copy = File::open(&paths[0]).unwrap();
    assert_eq!((code, copy.metadata().unwrap().len()), (0, size));
    for at in [0, size - 9] {
        let mut text = [0; 9];
        copy.read_exact_at(&mut text, at).unwrap();
        assert_eq!(&text, b"both ends");
    }
}

/// The program ends while its copy is still being made: nobody waits for the rest of it.
#[test]
fn a_program_that_ends_does_not_wait_for_a_copy() {
    let scene = Scene::new("big-gone");
    let person = scene.dir.join("person/Film.mkv");
    big(&person, 1 << 36, b"64 GiB, most of it a hole");
    let mut scene = scene.serve(Choice::File(person, false), true);
    let mut program = scene.program();
    let handle = program.ask("OpenFile", None, "modal");
    let folder = scene.dir.join("home/.ultar-files/1");
    until("the copy begins or is refused", || {
        folder.exists() || scene.asked.lock().unwrap().len() == 1
    });
    std::thread::sleep(Duration::from_millis(300));
    let begin = Instant::now();
    scene.files.take().unwrap().finish(false);
    assert!(begin.elapsed() < WAIT, "it waited");
    assert!(!scene.dir.join("home/.ultar-files").exists());
    drop((program, handle));
}

#[test]
fn garbage_ends_only_its_own_connection() {
    let scene = Scene::new("garbage").serve(Choice::Nothing, true);
    let mut other = scene.program();
    for junk in [
        &b"\0AUTH EXTERNAL 30\r\nBEGIN\r\nxxxxxxxxxxxxxxxxxxxxxxxx"[..],
        &[b'x'; 9000],
    ] {
        let mut bad = UnixStream::connect(scene.dir.join("run/bus")).unwrap();
        bad.set_read_timeout(Some(WAIT)).unwrap();
        let _ = bad.write_all(junk);
        let mut rest = Vec::new();
        assert!(bad.read_to_end(&mut rest).is_ok() || rest.is_empty());
    }
    assert_eq!(other.choose("OpenFile", None, false), (1, None));
}

/// Real toolkits (the libraries of GTK 3 and 4, on Xvfb): their native chooser comes to the portal,
/// opens the copy and saves into it as GIO does; cancelled, the program goes on. Without them the
/// test says so.
#[test]
fn gtk_programs_use_the_portal() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files_gtk.py");
    let run = |args: &[&str], env: &[(&str, String)]| {
        let mut command = std::process::Command::new("xvfb-run");
        command.args(["-a", "python3", script]).args(args);
        command.envs(env.iter().map(|(k, v)| (k, v)));
        command.env("GDK_BACKEND", "x11").env("NO_AT_BRIDGE", "1");
        let out = command.output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let mut checked = 0;
    for version in ["3", "4"] {
        let there = run(&[version, "there"], &[]).is_some_and(|o| o.contains("there"));
        if !there {
            eprintln!("skipped: GTK {version} (its library, python3, xvfb-run) not here");
            continue;
        }
        let scene = Scene::new(&format!("gtk{version}"));
        let person = scene.person("Mein Brief.txt", "dear reader");
        let mut scene = scene.serve(Choice::File(person.clone(), true), true);
        let env = |scene: &Scene| scene.files.as_ref().unwrap().env();
        let out = run(&[version], &env(&scene)).unwrap();
        let read = "Mein Brief.txt dear reader\nsaved";
        assert!(out.contains(read), "GTK {version}: {out}");
        scene.files.take().unwrap().finish(false);
        assert_eq!(text(&person), "saved by GTK", "GTK {version}");
        let scene = Scene::new(&format!("gtk{version}-no")).serve(Choice::Nothing, true);
        let out = run(&[version], &env(&scene)).unwrap();
        assert!(out.contains("cancelled"), "GTK {version}: {out}");
        checked += 1;
    }
    println!("GTK programs checked: {checked}");
}

/// The runtime of an Android app reads the system's answers from its standard input; its files
/// channel comes ahead of them, and both work side by side.
#[test]
fn an_android_app_has_its_files_beside_the_lines_of_its_runtime() {
    let scene = Scene::new("android");
    let letter = scene.person("Brief.txt", "dear reader");
    let (launcher, channel) = Launcher::start(vec![Choice::File(letter, true)], true);
    let (mut system, input) = UnixStream::pair().unwrap();
    send_ahead(&system, &channel).unwrap();
    drop(channel);
    let home = scene.dir.join("home");
    let runtime = "read -r a; echo \"$a\" >\"$HOME/heard\"; read -r b; test \"$b\" = end";
    let env = [(CHANNEL_ENV, ARRIVES), ("HOME", home.to_str().unwrap())];
    let program = ["/bin/sh", "-c", runtime];
    let input = OwnedFd::from(input).into();
    let mut h = Harness::start_input("android-files", &program, &env, input);
    system.write_all(b"granted\n").unwrap();
    let heard = || std::fs::read_to_string(home.join("heard")).unwrap_or_default();
    until("the runtime hears the line", || heard() == "granted\n");
    let mut program = Program::connect(&h.dir.join("run/bus"));
    let (code, path) = program.choose("OpenFile", None, false);
    let copy = std::fs::read_to_string(path.unwrap()).unwrap();
    assert_eq!((code, copy.as_str()), (0, "dear reader"));
    assert_eq!(launcher.questions(), [(Purpose::Edit, String::new())]);
    system.write_all(b"end\n").unwrap();
    assert_eq!(h.exit_code(WAIT), Some(0), "nothing of the lines is lost");
}
