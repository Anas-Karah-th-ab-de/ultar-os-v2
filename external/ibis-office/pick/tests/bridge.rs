//! The system's own choice for Ultar Office (OFFEN-PLAN 9.2d): what the person chose in the Files
//! window becomes a path the office opens or saves under, and the program's own window stays for
//! what the choice cannot give.
mod common;

use common::*;
use std::cell::RefCell;
use std::fs::File;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use ultar_bus::messages::filepick::Purpose;
use ultar_bus::messages::launcher::{Pick, PickReply};
use ultar_bus::{Broker, Call, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_office_pick::args::Request;
use ultar_office_pick::bridge::{answer, copy_in, Choice, Chosen, KEEP};
use ultar_office_pick::output::{Answer, EXIT_CANCELLED, EXIT_CHOSEN};
use ultar_office_pick::place::FsError;

/// A launcher that says what the test wrote down, and what it was asked.
#[derive(Default)]
struct Says {
    next: RefCell<Vec<Chosen>>,
    asked: RefCell<Vec<(Purpose, String)>>,
}

impl Says {
    fn new(mut answers: Vec<Chosen>) -> Says {
        answers.reverse();
        Says {
            next: RefCell::new(answers),
            asked: RefCell::default(),
        }
    }

    fn asked(&self) -> Vec<(Purpose, String)> {
        self.asked.borrow().clone()
    }
}

impl Choice for Says {
    fn ask(&self, purpose: Purpose, start: &str) -> Chosen {
        self.asked.borrow_mut().push((purpose, start.to_owned()));
        self.next.borrow_mut().pop().expect("one more question")
    }
}

fn request(t: &Tmp, words: &[&str]) -> Request {
    let areas = t.areas().display().to_string();
    let words: Vec<String> = words.iter().map(|w| w.replace("AREAS", &areas)).collect();
    ultar_office_pick::args::parse(words).unwrap()
}

fn asks(t: &Tmp, words: &[&str], says: &Says) -> Option<Result<Answer, FsError>> {
    answer(&request(t, words), &t.roots(), &t.0.join("picked"), says)
}

fn chosen(path: &Path) -> Option<Result<Answer, FsError>> {
    Some(Ok(Answer {
        code: EXIT_CHOSEN,
        stdout: format!("{}\n", path.display()),
    }))
}

#[test]
fn a_document_of_the_own_areas_is_opened_where_it_is() {
    let t = Tmp::new();
    std::fs::write(t.path("documents/Brief 1.docx"), b"x").unwrap();
    let file = t.path("documents/Brief 1.docx");
    let says = Says::new(vec![Chosen::Path(file.clone())]);
    let words = ["open", "--ext", "docx,xlsx", "--start", "AREAS/downloads"];
    assert_eq!(asks(&t, &words, &says), chosen(&file));
    assert_eq!(
        says.asked(),
        [(Purpose::Edit, "files://downloads/".to_owned())]
    );
    // no path the launcher names is printed unchecked: outside the areas, gone, a folder
    for bad in ["../outside/secret.docx", "documents/gone.docx", "documents"] {
        let says = Says::new(vec![Chosen::Path(t.path(bad))]);
        assert!(asks(&t, &["open"], &says).unwrap().is_err(), "{bad}");
    }
}

#[test]
fn a_file_from_elsewhere_becomes_a_copy_for_reading_only() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new();
    let original = t.0.join("outside/secret.docx");
    let given = File::open(&original).unwrap();
    let says = Says::new(vec![Chosen::File(given, "Foto ä.png".to_owned())]);
    let words = ["open", "--title-key", "picture"];
    let copy = t.0.join("picked/1/Foto ä.png");
    assert_eq!(asks(&t, &words, &says), chosen(&copy));
    assert_eq!(
        says.asked(),
        [(Purpose::File, "files://documents/".to_owned())]
    );
    assert_eq!(std::fs::read(&copy).unwrap(), b"secret");
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&copy), mode(&t.0.join("picked"))), (0o400, 0o700));
    // the newest copies stay; a name that is none is not used
    for _ in 0..KEEP + 3 {
        let given = File::open(&original).unwrap();
        copy_in(&t.0.join("picked"), "../x", given).unwrap();
    }
    let kept = std::fs::read_dir(t.0.join("picked")).unwrap().count();
    assert_eq!(kept, KEEP);
    let newest = t.0.join(format!("picked/{}/file", KEEP + 4));
    assert!(newest.exists() && !copy.exists() && original.exists());
}

#[test]
fn save_as_names_the_place_and_the_format_of_the_ending() {
    let t = Tmp::new();
    let words = [
        "save",
        "--start",
        "AREAS/documents",
        "--name",
        "Brief",
        "--format",
        "Word:docx",
        "--format",
        "PDF:pdf",
    ];
    let saved = |name: &str, format: &str| {
        let path = t.path(&format!("documents/{name}"));
        Some(Ok(Answer {
            code: EXIT_CHOSEN,
            stdout: format!("{}\n{format}\n", path.display()),
        }))
    };
    let at = |name: &str| Chosen::Path(t.path(&format!("documents/{name}")));
    let says = Says::new(vec![at("Brief.docx")]);
    assert_eq!(asks(&t, &words, &says), saved("Brief.docx", "0"));
    let start = "files://documents/Brief.docx".to_owned();
    assert_eq!(says.asked(), [(Purpose::Save, start)]);
    let says = Says::new(vec![at("Brief.PDF")]);
    assert_eq!(asks(&t, &words, &says), saved("Brief.PDF", "1"));
    // the ending was taken off: it comes back, and what is there is replaced only when asked
    let says = Says::new(vec![at("Neu")]);
    assert_eq!(asks(&t, &words, &says), saved("Neu.docx", "0"));
    std::fs::write(t.path("documents/Neu.docx"), b"there").unwrap();
    let says = Says::new(vec![at("Neu"), at("Neu.docx")]);
    assert_eq!(asks(&t, &words, &says), saved("Neu.docx", "0"));
    assert_eq!(says.asked()[1].1, "files://documents/Neu.docx");
    let says = Says::new(vec![at("Neu"), Chosen::Cancelled]);
    let cancelled = asks(&t, &words, &says).unwrap().unwrap();
    assert_eq!(
        (cancelled.code, cancelled.stdout.as_str()),
        (EXIT_CANCELLED, "")
    );
    // without formats the name stays as it was typed
    let says = Says::new(vec![at("Neu")]);
    assert_eq!(asks(&t, &["save", "--name", "x"], &says), saved("Neu", "-"));
}

#[test]
fn what_the_choice_cannot_give_stays_with_the_own_window() {
    let t = Tmp::new();
    for words in [&["open", "--multiple"][..], &["open", "--folders"]] {
        let says = Says::new(Vec::new());
        assert_eq!(asks(&t, words, &says), None);
        assert!(says.asked().is_empty());
    }
    for words in [&["open"][..], &["save", "--name", "a.docx"]] {
        let says = Says::new(vec![Chosen::Refused]);
        assert_eq!(asks(&t, words, &says), None);
    }
    let says = Says::new(vec![Chosen::Cancelled]);
    let cancelled = asks(&t, &["open"], &says).unwrap().unwrap();
    assert_eq!(
        (cancelled.code, cancelled.stdout.as_str()),
        (EXIT_CANCELLED, "")
    );
}

const POLICY: &str = "[[rule]]\nidentity = \"system.launcher\"\nregister = [\"launcher\"]\n\
                      pass_fd = [\"launcher.pick\"]\n\
                      [[rule]]\nidentity = \"app.office-suite\"\ncall = [\"launcher.pick\"]\n";

/// The program itself, as ibisOffice starts it, with a launcher on a real bus.
#[test]
fn the_program_prints_the_path_the_launcher_names() {
    let t = Tmp::new();
    let letter = t.path("documents/Brief.docx");
    std::fs::write(&letter, b"x").unwrap();
    let fixed = |name: &str| std::sync::Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let socket = |name: &str| t.0.join(name);
    let _broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&socket("launcher.sock"), fixed("system.launcher"))
        .listen(&socket("office.sock"), fixed("app.office-suite"))
        .start()
        .unwrap();
    let options = ClientOptions::named("launcher");
    let launcher = Client::connect(&socket("launcher.sock"), options).unwrap();
    let endpoint = launcher.register("launcher").unwrap();
    let named = Some(letter.display().to_string());
    let other = t.0.join("outside/secret.docx");
    std::thread::spawn(move || {
        endpoint.run(|request| {
            if request.method() != Pick::METHOD {
                // what the office shows now, for another device (`shown.rs`)
                return drop(request.fail(ErrorCode::UnknownMethod));
            }
            let call = request.decode::<Pick>().unwrap();
            assert!(call.by_path);
            let reply = |name: Option<&str>, path| PickReply {
                name: name.map(str::to_owned),
                path,
            };
            let _ = match (call.purpose, call.start.as_str()) {
                (Purpose::Edit, _) => request.reply(&reply(Some("Brief.docx"), named.clone())),
                (Purpose::File, _) => {
                    let file = File::open(&other).unwrap();
                    request.reply_with_fds(&reply(Some("a.png"), None), &[file.as_fd()])
                }
                (_, "files://documents/no") => request.reply(&reply(None, None)),
                _ => request.fail(ErrorCode::PermissionDenied),
            };
        })
    });
    let run = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ultar-office-pick"))
            .args(words)
            .env_clear()
            .env("ULTAR_APP_ID", "office-suite")
            .env("ULTAR_AREAS", t.areas())
            .env("ULTAR_BUS_SOCKET", socket("office.sock"))
            .env("HOME", socket("data"))
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    assert_eq!(run(&["open"]), (Some(0), format!("{}\n", letter.display())));
    let (code, copy) = run(&["open", "--title-key", "picture"]);
    let copy = PathBuf::from(copy.trim_end());
    assert_eq!((code, &copy), (Some(0), &socket("data/picked/1/a.png")));
    assert_eq!(std::fs::read(copy).unwrap(), b"secret");
    assert_eq!(run(&["save", "--name", "no"]), (Some(1), String::new()));
    // refused: the program's own window – there is no compositor here, which it says
    assert_eq!(run(&["save", "--name", "yes"]), (Some(2), String::new()));
}
