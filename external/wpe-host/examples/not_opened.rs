//! What the browser's window shows when a page is not opened (OFFEN-PLAN 2.10b), with the real
//! WebKit and without a screen: the window (`Browser`), its gate and the engine host as the
//! browser starts them, the addresses typed. Over TLS the gate has no page to send: WebKit shows
//! an empty one, or stays at the page before without a word. The window has to say why, with the
//! address that was typed, and "Back" has to lead to the page before. No network is needed: the
//! names end in `.invalid`, and the page that is open meanwhile is the gate's own.
//!
//! `not_opened <ultar-web-engine>` – prints every step and `WPE-NOT-OPENED: OK`, or ends with
//! exit code 1 naming the step that failed. With `tls` behind it, it goes on with sites whose
//! certificate is not taken (OFFEN-PLAN 2.25): the window names the reason and the days, and the
//! way back. `tools/release/web-check.sh` has the servers and the names for that.

use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::Size;
use ultar_web::app::{Browser, FilesApp};
use ultar_web::chrome::Act;
use ultar_web::engine::certificate::Flaw;
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::model::tabs::Tab;
use ultar_web::privacy::gate::{pages::Pages, sites::Why, Gate};

type Failure = Box<dyn std::error::Error>;
type Window = Browser<RemoteEngine>;

/// How long one step may take.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long what the window says has to stay.
const STAYS: Duration = Duration::from_secs(3);
/// Over TLS, of a site nobody knows.
const NOBODY: &str = "https://gibtsnicht.invalid/";
/// The same without TLS: the gate answers with a page.
const PAGE: &str = "http://auch-nicht.invalid/";
/// A site whose certificate is taken.
const GOOD: &str = "https://gut.example:8451/seite.html";

/// A site whose certificate is not taken: the step, its address, and the reason to be named.
type Bad = (&'static str, &'static str, fn(Flaw) -> bool);

const BAD: [Bad; 5] = [
    (
        "nobody vouches for it",
        "https://selbst.example:8452/falsch.html",
        |flaw| flaw == Flaw::Issuer,
    ),
    (
        "made out for another name",
        "https://anderer.example:8451/falsch.html",
        |flaw| flaw == Flaw::Name,
    ),
    // (it counted until 1 January 2021)
    (
        "expired",
        "https://alt.example:8453/falsch.html",
        |flaw| matches!(flaw, Flaw::Expired { until, .. } if until == 1_609_459_200),
    ),
    // (it counts from 1 January 2100)
    (
        "the clock is wrong",
        "https://neu.example:8454/falsch.html",
        |flaw| matches!(flaw, Flaw::Clock { from, .. } if from == 4_102_444_800),
    ),
    // (the site says so itself, in what it sends along with its certificate)
    (
        "withdrawn",
        "https://weg.example:8455/falsch.html",
        |flaw| flaw == Flaw::Revoked,
    ),
];

fn start(program: &str) -> Result<Window, Failure> {
    let folder = std::env::temp_dir().join(format!("ultar-wpe-shut-{}", std::process::id()));
    let (profile, downloads) = (folder.join("profile"), folder.join("downloads"));
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    let gate = Gate::start_via(None, Pages::new(&words()?))?;
    let engine = RemoteEngine::start(&HostConfig {
        program: program.into(),
        cell: None,
        profile,
        downloads,
        user_agent: "UltarWeb/shut".into(),
        filter: None,
        proxy: Some(gate.proxy_url()),
        proxy_socket: None,
        audio_socket: None,
        direct: false,
        spatial: false,
    })?;
    let env = PaintEnv::new(Lang::De, ThemeKind::Light);
    let size = Size::new(900.0, 600.0);
    let ui = Ui::new(env, InputMode::Pointer, size, words()?).map_err(|e| format!("{e:?}"))?;
    let files = Box::new(FilesApp {
        program: "/nonexistent".into(),
    });
    let window = Browser::new(engine, ui, None, files).map_err(|e| format!("{e:?}"))?;
    Ok(window.with_sites(gate.sites()))
}

fn words() -> Result<ultar_i18n::Translator, Failure> {
    Ok(ultar_web::catalog::translator(Lang::De)?)
}

/// The tab in front, once `wanted` holds of it; it has to hold for a while from then on.
fn until(w: &mut Window, step: &str, wanted: impl Fn(&Tab) -> bool) -> Result<(), Failure> {
    let (end, mut since) = (Instant::now() + PATIENCE, None);
    loop {
        let turn = Some(Duration::from_millis(50));
        w.pump(turn).map_err(|e| format!("step {step}: {e:?}"))?;
        let tab = w.state().tabs.active().ok_or("no tab")?;
        since = wanted(tab).then(|| since.unwrap_or_else(Instant::now));
        if since.is_some_and(|s: Instant| s.elapsed() >= STAYS) {
            println!("step {step}: ok ({} {:?})", tab.url, tab.refused);
            return Ok(());
        }
        if Instant::now() > end {
            return Err(format!("step {step}: {tab:?}").into());
        }
    }
}

fn types(w: &mut Window, address: &str) -> Result<(), Failure> {
    let field = w.chrome().address;
    let typed = w.open_typed(address, field);
    typed.map_err(|e| format!("{address}: {e:?}").into())
}

/// The window says `why` in place of a page, and the address typed stands there.
fn shut(w: &mut Window, step: &str, address: &str, why: Why) -> Result<(), Failure> {
    until(w, step, |t| t.refused == Some(why) && t.url == address)?;
    let tab = w.state().tabs.active().ok_or("no tab")?;
    match w.chrome().page.is_none() && !tab.crashed {
        true => Ok(()),
        false => Err(format!("step {step}: a page beside it, {tab:?}").into()),
    }
}

fn press(w: &mut Window, node: NodeId) -> Result<(), Failure> {
    let kind = ActionKind::Activated;
    let pressed = w.handle_actions(&[Action { node, kind }]);
    pressed.map_err(|e| format!("{e:?}").into())
}

/// The window says of every one of [`BAD`] what is wrong with it, and leads back.
fn certificates(w: &mut Window) -> Result<(), Failure> {
    let good = |t: &Tab| {
        let opened = t.refused.is_none() && !t.loading && t.secure;
        opened && t.url == GOOD && t.title == "geraet"
    };
    types(w, GOOD)?;
    until(w, "a certificate that is taken", good)?;
    for (step, address, right) in BAD {
        types(w, address)?;
        let says = |t: &Tab| {
            let named = matches!(t.refused, Some(Why::Certificate(flaw)) if right(flaw));
            named && t.url == address && !t.crashed && !t.secure
        };
        until(w, step, says)?;
        let back = w.chrome().node(Act::LeaveRefused);
        press(w, back.ok_or("no way back")?)?;
        until(w, "back to the page", good)?;
    }
    Ok(())
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (program, tls) = match args.as_slice() {
        [program] => (program, false),
        [program, tls] if tls == "tls" => (program, true),
        _ => return Err("usage: not_opened <ultar-web-engine> [tls]".into()),
    };
    let mut w = start(program)?;
    types(&mut w, NOBODY)?;
    shut(&mut w, "first page of a tab", NOBODY, Why::Unreachable)?;
    types(&mut w, PAGE)?;
    let page = |t: &Tab| t.refused.is_none() && t.url == PAGE && !t.loading;
    until(&mut w, "a page after it", page)?;
    types(&mut w, NOBODY)?;
    shut(&mut w, "after a page", NOBODY, Why::Unreachable)?;
    let back = w.chrome().back;
    press(&mut w, back)?;
    until(&mut w, "back to the page", page)?;
    types(&mut w, "192.168.1.1")?;
    shut(&mut w, "home network", "http://192.168.1.1/", Why::Local)?;
    if tls {
        certificates(&mut w)?;
    }
    println!("WPE-NOT-OPENED: OK");
    Ok(())
}
