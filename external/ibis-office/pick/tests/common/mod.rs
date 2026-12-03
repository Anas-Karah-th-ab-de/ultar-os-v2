//! Helpers of the integration tests: a temporary areas directory.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use ultar_office_pick::action::{Effect, Msg};
use ultar_office_pick::args::{self, Format, Mode, Open, Request, Save, Usage};
use ultar_office_pick::place::{Loc, Roots};
use ultar_office_pick::state::State;
use ultar_office_pick::update::{self, update};

pub mod gui;

static N: AtomicU32 = AtomicU32::new(0);

/// A fresh directory with an `areas` folder (documents, downloads, media-pictures) and an
/// `outside` folder beside it.
pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new() -> Tmp {
        let dir = std::env::temp_dir().join(format!(
            "ultar-office-pick-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for d in [
            "areas/documents",
            "areas/downloads",
            "areas/media-pictures",
            "outside",
        ] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("outside/secret.docx"), b"secret").unwrap();
        // the directory as the system spells it (a temporary directory may itself be a link)
        Tmp(dir.canonicalize().unwrap())
    }

    /// An empty areas directory.
    pub fn bare() -> Tmp {
        let t = Tmp::new();
        std::fs::remove_dir_all(t.areas()).unwrap();
        std::fs::create_dir(t.areas()).unwrap();
        t
    }

    pub fn areas(&self) -> PathBuf {
        self.0.join("areas")
    }

    /// A path below the areas.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.areas().join(rel)
    }

    pub fn dir(&self, rel: &str) {
        std::fs::create_dir_all(self.path(rel)).unwrap();
    }

    pub fn write(&self, rel: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    /// A symbolic link at `rel` (below the areas) to `to`.
    pub fn link(&self, rel: &str, to: &Path) {
        std::os::unix::fs::symlink(to, self.path(rel)).unwrap();
    }

    pub fn roots(&self) -> Roots {
        Roots::open(&self.areas())
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The place `parts` below the root called `area`.
pub fn loc(roots: &Roots, area: &str, parts: &[&str]) -> Loc {
    let root = roots.all().iter().position(|r| r.name == area).unwrap();
    parts
        .iter()
        .fold(Loc::root(root), |l, p| l.child(p).unwrap())
}

pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

pub fn parse(line: &[&str]) -> Result<Request, Usage> {
    args::parse(strings(line))
}

pub fn open_request(open: Open) -> Request {
    Request {
        mode: Mode::Open(open),
        start: None,
    }
}

pub fn save_request(name: &str, formats: &[(&str, &[&str])]) -> Request {
    let formats = formats
        .iter()
        .map(|(label, endings)| Format {
            label: (*label).to_owned(),
            endings: strings(endings),
        })
        .collect();
    Request {
        mode: Mode::Save(Save {
            name: name.to_owned(),
            formats,
        }),
        start: None,
    }
}

/// A state over `t` with the folder `parts` of documents listed.
pub fn state(t: &Tmp, request: Request, parts: &[&str]) -> (State, Roots) {
    let roots = t.roots();
    let places = roots.all().iter().map(|r| r.name.clone()).collect();
    let mut s = State::new(request, places, Some(loc(&roots, "documents", parts)));
    run(&mut s, &roots, vec![Effect::List]);
    (s, roots)
}

/// What the glue does with the effects.
pub fn run(s: &mut State, roots: &Roots, mut effects: Vec<Effect>) {
    while let Some(e) = effects.pop() {
        let folder = s.folder.clone().unwrap();
        let msg = match e {
            Effect::List => Msg::Listed(roots.list(&folder, &update::filter(s))),
            Effect::Probe(name) => {
                let found = roots.probe(&folder, &name);
                Msg::Probed(name, found)
            }
        };
        effects.extend(update(s, msg));
    }
}

pub fn send(s: &mut State, roots: &Roots, msg: Msg) {
    let effects = update(s, msg);
    run(s, roots, effects);
}

pub fn board(t: &Tmp) {
    t.dir("documents/عقود");
    t.write("documents/عقود/عقد.docx");
    t.write("documents/تقرير.docx");
    t.write("documents/ميزانية.xlsx");
    t.write("documents/notes.txt");
}
