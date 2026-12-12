//! `ultar-appkit-run` – the runtime of an app the helper put together from a plan: it shows
//! the plan's screens and keeps the rows (APP-RULES §2: start, connect, loop; the logic lives
//! in the library, [`ultar_appkit::run`]).
//!
//! The App-Builder puts this program into every such app's package beside its plan; the
//! app runs it in its own cell like any app (profile `app.standard`).
//! Environment: `ULTAR_COMPOSITOR_SOCKET` (default `/run/ultar/ui/compositor`), `ULTAR_APP`
//! (the package's folder, default `/app`), `ULTAR_APP_DATA` (default `/data`), `ULTAR_AREAS`
//! (default `/areas`: documents are written to `<areas>/documents/<app>` when the app has
//! that area), `ULTAR_APP_ID` (the app's id for the compositor).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use ultar_appkit::i18n;
use ultar_appkit::plan::{self, Plan};
use ultar_appkit::run::{Act, App, Places};
use ultar_appkit::window::{self, Target};
use ultar_i18n::{Lang, Translator};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::event::ActionKind;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const COMPOSITOR_DEFAULT: &str = "/run/ultar/ui/compositor";
const POLL: Duration = Duration::from_millis(100);
/// Largest plan read.
const MAX_PLAN: u64 = 1024 * 1024;

fn path_var(name: &str, default: &str) -> PathBuf {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from(default), PathBuf::from)
}

fn load(dir: &Path) -> Option<Plan> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(dir.join("app.uapp"))
        .ok()?
        .take(MAX_PLAN)
        .read_to_string(&mut text)
        .ok()?;
    let plan: Plan = serde_json::from_str(&text).ok()?;
    plan::fault(&plan).is_none().then_some(plan)
}

/// Where the app keeps rows and writes documents (documents only when it was given them).
fn places(plan: &Plan, seed: PathBuf) -> Places {
    let documents = path_var("ULTAR_AREAS", "/areas").join("documents");
    let out = documents
        .is_dir()
        .then(|| documents.join(plan::id_of(&plan.name)));
    Places {
        data: path_var("ULTAR_APP_DATA", "/data"),
        seed,
        out,
    }
}

/// One press or entry: whether the window must be built again, and what gets the focus then.
fn handle(
    app: &mut App,
    target: Target,
    kind: &ActionKind,
    text: String,
    tr: &Translator,
) -> (bool, Option<Target>) {
    match (target, kind) {
        (Target::Act(act), ActionKind::Activated) => {
            app.act(act, tr);
            return (true, None);
        }
        (Target::Search, ActionKind::TextChanged) => {
            app.search = text;
            return (true, Some(Target::Search));
        }
        (Target::Amount, ActionKind::TextChanged) => app.amount = text,
        (Target::Code, ActionKind::TextChanged) => app.code = text,
        (Target::Field { table, field }, ActionKind::TextChanged) => {
            app.set_field(&table, &field, &text);
        }
        (Target::Flag { table, field }, ActionKind::Toggled(on)) => {
            let word = if *on { "yes" } else { "no" };
            app.set_field(&table, &field, word);
        }
        (Target::Choice { table, field }, ActionKind::Selected(i)) => {
            let choice = app
                .plan
                .table(&table)
                .and_then(|t| t.field(&field))
                .and_then(|f| i.checked_sub(1).and_then(|i| f.choices.get(i)).cloned())
                .unwrap_or_default();
            app.set_field(&table, &field, &choice);
        }
        (Target::Rows(part), ActionKind::Selected(row)) => {
            app.act(Act::Choose { part, row: *row }, tr);
            return (true, None);
        }
        _ => {}
    }
    (false, None)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let seed = path_var("ULTAR_APP", "/app");
    let plan = load(&seed).ok_or("app.uapp missing or not sound")?;
    let places = places(&plan, seed);
    let app_id = std::env::var("ULTAR_APP_ID").unwrap_or_else(|_| "local.app".to_owned());
    let lang = Lang::from_env();
    let tr = i18n::translator(lang);
    let env = PaintEnv::new(lang, ThemeKind::Dark).with_session(false);
    let ui = Ui::new(
        env,
        InputMode::Pointer,
        Size::new(960.0, 680.0),
        i18n::translator(lang),
    )?;
    let socket =
        std::env::var("ULTAR_COMPOSITOR_SOCKET").unwrap_or_else(|_| COMPOSITOR_DEFAULT.to_string());
    let client = Client::connect(Path::new(&socket), &app_id)?;
    let mut win = UiWindow::new(client, &WindowConfig::toplevel(&plan.name), ui)?;
    let mut app = App::open(plan, places);
    let mut built = window::build(win.ui_mut(), &app)?;
    loop {
        let actions = win.dispatch(Some(POLL))?;
        if win.window().close_requested() {
            return Ok(());
        }
        let mut dirty = false;
        let mut focus = None;
        for a in actions {
            let Some(target) = built.targets.get(&a.node).cloned() else {
                continue;
            };
            let text = win.ui_mut().text(a.node).unwrap_or_default().to_owned();
            let (again, to) = handle(&mut app, target, &a.kind, text, &tr);
            dirty |= again;
            focus = to.or(focus);
        }
        if dirty {
            built = window::build(win.ui_mut(), &app)?;
            if let Some(node) = focus.and_then(|t| built.node(&t)) {
                win.ui_mut().focus(node)?;
            }
        }
        win.draw()?;
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-appkit-run: {e}");
            ExitCode::FAILURE
        }
    }
}
