//! An app of this device where no language model runs (a test machine, a VM): lays out a project from
//! a template as the helper's `app_start` does, packs and signs it with a key made for it, and hands
//! it to the launcher, which asks an administrator (OFFEN-PLAN 11.13). What the person does with
//! the app – and the camera's question – comes after that.
//!
//! `made_app <template> <name> <ultar-appkit-run> <empty folder> [ar|en|de]`
//!
//! As root in Ultar: `ULTAR_BUS_SOCKET` names the administrator's socket. Last line
//! `MADE-APP: <id>` or `MADE-APP: FEHLER <what>`.

use std::path::Path;
use ultar_appbuilder::{devkey, kit, package, project};
use ultar_appkit::{i18n, templates};
use ultar_bus::{Client, ClientOptions};
use ultar_i18n::Lang;

/// The administrator's bus socket.
const BUS: &str = "/run/ultar/bus/system.sock";

fn run(args: &[String]) -> Result<String, String> {
    let [template, name, runtime, folder, rest @ ..] = args else {
        return Err("<template> <name> <ultar-appkit-run> <empty folder> [ar|en|de]".to_owned());
    };
    let lang = match rest.first().map(String::as_str) {
        Some("de") => Lang::De,
        Some("en") => Lang::En,
        _ => Lang::Ar,
    };
    let plan = templates::make(template, name, &i18n::translator(lang)).ok_or("no template")?;
    let folder = Path::new(folder);
    let dir = kit::start(folder, Path::new(runtime), &plan, &[], template);
    let dir = dir.map_err(|e| format!("project: {e:?}"))?;
    let checked = project::check(&dir).map_err(|e| format!("check: {e:?}"))?;
    let key = devkey::load_or_create(&folder.join("key")).map_err(|e| format!("key: {e:?}"))?;
    let made = package::build(&checked, &key).map_err(|e| format!("package: {e:?}"))?;
    println!("made: {}", made.display());
    let socket = std::env::var("ULTAR_BUS_SOCKET").unwrap_or_else(|_| BUS.to_owned());
    let bus = Client::connect(Path::new(&socket), ClientOptions::named("made-app"));
    let bus = bus.map_err(|e| format!("bus: {e:?}"))?;
    package::install(&bus, &made, &key).map_err(|e| format!("install: {e:?}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(id) => println!("MADE-APP: {id}"),
        Err(what) => println!("MADE-APP: FEHLER {what}"),
    }
}
