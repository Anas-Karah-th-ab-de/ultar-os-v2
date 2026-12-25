//! `ultar-settings` – the Settings app as a compositor client.
//!
//! ```text
//! ultar-settings [--compositor PATH] [--bus PATH] [--lang ar|en|de] [--light]
//!                [--area ID] [--catalogs DIR] [--documents DIR] [--without mesh]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--bus` to `$ULTAR_BUS_SOCKET`,
//! `--catalogs` (service catalogs `<dir>/<service>/<lang>.ftl`) to `$ULTAR_CATALOGS`,
//! `--documents` to `$ULTAR_DOCUMENTS`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;
use ultar_bus::messages::mesh::PairJoin;
use ultar_bus::messages::net::NetCode;
use ultar_bus::{Client as Bus, ClientOptions};
use ultar_i18n::Lang;
use ultar_pick::Openings;
use ultar_settings::areas::{area_of_uri, index_of, AREAS, HOME};
use ultar_settings::service::bus::{
    BusAccount, BusDevices, BusDisplay, BusSettings, BusStatus, BusUpdate, ClipboardQueue,
    DocumentsFiles,
};
use ultar_settings::service::mesh::BusMesh;
use ultar_settings::service::Ports;
use ultar_settings::state::SubPage;
use ultar_settings::update::pages::of_uri;
use ultar_settings::{portrait, App, AppError};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::Request;
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// App id towards compositor and bus: the desktop shell's name of Settings, so the window belongs
/// to the bar button of Settings (found in VMware: a second, nameless button appeared).
const APP_ID: &str = "org.ultar.settings";
/// How often services are followed while idle.
const POLL: Duration = Duration::from_millis(500);

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    lang: Lang,
    light: bool,
    /// The image has no device mesh.
    without_mesh: bool,
    area: usize,
    /// The page below the area (`settings://sharing/developer`).
    page: SubPage,
    catalogs: Option<PathBuf>,
    documents: Option<PathBuf>,
    /// A pairing the camera read from a QR code (`settings://mesh/pair?device=…&code=…`).
    pair: Option<PairJoin>,
    /// The Wi-Fi network of a code the camera read.
    net: Option<NetCode>,
}

/// What the window shows first: the area `settings://<area>[/<page>]` names – else the start
/// page – and the page below it.
fn first(uri: Option<&str>) -> (usize, SubPage) {
    let area = uri.and_then(area_of_uri).or_else(|| index_of(HOME));
    (area.unwrap_or(0), uri.map(of_uri).unwrap_or_default())
}

/// What the window starts with; `uri` is the address the launcher hands over.
fn parse(uri: Option<&str>, args: impl Iterator<Item = String>) -> Result<Options, AppError> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (area, page) = first(uri);
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        bus: env("ULTAR_BUS_SOCKET"),
        lang: Lang::from_env(),
        light: false,
        without_mesh: false,
        area,
        page,
        catalogs: env("ULTAR_CATALOGS"),
        documents: env("ULTAR_DOCUMENTS"),
        pair: uri.and_then(PairJoin::from_link),
        net: uri.and_then(NetCode::from_link),
    };
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(AppError::Usage);
        match arg.as_str() {
            "--compositor" => o.compositor = Some(value()?.into()),
            "--bus" => o.bus = Some(value()?.into()),
            "--lang" => o.lang = Lang::parse(&value()?).ok_or(AppError::Usage)?,
            "--light" => o.light = true,
            "--area" => {
                let area = index_of(&value()?).ok_or(AppError::Usage)?;
                // the launcher names the area of the address once more (`[open] page_arg`)
                if area != o.area {
                    (o.area, o.page) = (area, SubPage::None);
                }
            }
            "--catalogs" => o.catalogs = Some(value()?.into()),
            "--documents" => o.documents = Some(value()?.into()),
            // the image has no such part (OFFEN-PLAN 6.6): no page for it
            "--without" => match value()?.as_str() {
                "mesh" => o.without_mesh = true,
                _ => return Err(AppError::Usage),
            },
            _ => return Err(AppError::Usage),
        }
    }
    Ok(o)
}

/// This window: the mesh's page asks it for the right to bring the camera up.
type Shared = Rc<RefCell<UiWindow>>;

fn ports(bus: &Bus, documents: PathBuf, clipboard: ClipboardQueue, window: &Shared) -> Ports {
    let window = window.clone();
    let token = move || window.try_borrow_mut().ok()?.activation_token().ok()?;
    Ports {
        // /etc/os-release, else /usr/lib/os-release (os-release(5)): an app's cell sees /usr only
        os_release: ["/etc/os-release", "/usr/lib/os-release"]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file()),
        settings: Box::new(BusSettings::new(bus.clone())),
        display: Box::new(BusDisplay::new(bus.clone())),
        devices: Box::new(BusDevices(bus.clone())),
        update: Box::new(BusUpdate::new(bus.clone())),
        account: Box::new(BusAccount(bus.clone())),
        net: Box::new(ultar_settings::service::net::BusNet::new(bus.clone())),
        mesh: Box::new(BusMesh::new(bus).brings_up(token)),
        foreign: Box::new(ultar_settings::service::foreign::BusForeign::new(bus)),
        assistant: ultar_settings::service::AssistantPorts {
            cloud: Box::new(ultar_settings::service::cloud::BusCloud::new(bus)),
            voice: Box::new(ultar_settings::service::voice::BusVoice::new(bus)),
            models: Box::new(ultar_settings::service::models::BusModels::new(bus)),
            flows: Box::new(ultar_settings::service::flows::BusFlows::new(bus)),
            memory: Box::new(ultar_settings::service::memory::BusMemory::new(bus)),
        },
        status: Box::new(BusStatus::new(bus)),
        system: Box::new(ultar_settings::service::system::BusSystem::new(bus.clone())),
        files: Box::new(DocumentsFiles { dir: documents }),
        picker: Box::new(ultar_settings::service::picker::BusPicker::new(bus)),
        clipboard: Box::new(clipboard),
    }
}

/// The address asked for while this window is open (quick settings, the camera's QR code); the
/// window comes to the front with the token of that action.
fn asked(
    window: &mut UiWindow,
    openings: &mut Option<Openings>,
) -> Result<Option<String>, ultar_surface::client::ClientError> {
    let Some(asked) = openings.as_mut().and_then(Openings::take) else {
        return Ok(None);
    };
    if let Some(token) = asked.activation_token.filter(|token| *token != 0) {
        let surface = window.window().surface();
        let front = Request::Activate { surface, token };
        window.client_mut().send(&front)?;
    }
    Ok(asked.uri)
}

fn surface_err(e: ultar_surface::client::ClientError) -> AppError {
    AppError::Surface(e.to_string())
}

fn run(o: Options) -> Result<(), AppError> {
    let socket = o.compositor.ok_or(AppError::Usage)?;
    let bus_path = o.bus.ok_or(AppError::Usage)?;
    let bus = Bus::connect(&bus_path, ClientOptions::named(APP_ID))
        .map_err(|e| AppError::Surface(e.to_string()))?;
    let documents = o.documents.unwrap_or_else(|| PathBuf::from("documents"));
    let clipboard = ClipboardQueue::default();
    let tr = ultar_settings::i18n::translator(o.lang, o.catalogs.as_deref());
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let ui = Ui::new(
        PaintEnv::new(o.lang, theme).with_session(o.light),
        InputMode::Pointer,
        Size::new(1.0, 1.0),
        tr,
    )?;
    let client = Client::connect(&socket, APP_ID).map_err(surface_err)?;
    let title = ui.translator().t("app.settings.name").into_owned();
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui).map_err(surface_err)?;
    // this window follows the look from settingsd itself (with large text and high contrast)
    window.set_follow_look(false);
    let placeholder = Ui::new(
        PaintEnv::new(o.lang, theme).with_session(o.light),
        InputMode::Pointer,
        Size::new(1.0, 1.0),
        ultar_settings::i18n::translator(o.lang, None),
    )?;
    let ui = std::mem::replace(window.ui_mut(), placeholder);
    let window = Rc::new(RefCell::new(window));
    let mut app = App::new(
        ui,
        ports(&bus, documents, clipboard.clone(), &window),
        o.area.min(AREAS.len() - 1),
    )?;
    app.marked_area_in_view();
    if o.without_mesh {
        app.leave_out_mesh()?;
    }
    if !o.light {
        app.apply_stored_theme();
    }
    app.open_page(o.page)?;
    if let Some(join) = o.pair.clone() {
        app.offer_pairing(join)?;
    }
    if let Some(net) = &o.net {
        app.offer_network(net)?;
    }
    std::mem::swap(window.borrow_mut().ui_mut(), &mut app.ui);
    // Alt+arrow (back, S15) reaches the app before the widget tree moves the focus with it.
    let shortcuts = ultar_settings::update::back::is_shortcut;
    window.borrow_mut().set_shortcuts(Some(shortcuts));
    let mut openings = Openings::follow(bus.clone(), APP_ID);
    while turn(&window, &mut app, &mut openings, &clipboard)? {}
    Ok(())
}

/// One turn: what the person did, an address asked for meanwhile, the services. The window is not
/// borrowed while the app works, so a page can ask it for a token. `false`: it was closed.
fn turn(
    window: &Shared,
    app: &mut App,
    openings: &mut Option<Openings>,
    clipboard: &ClipboardQueue,
) -> Result<bool, AppError> {
    let mut front = window.borrow_mut();
    let size = front.ui_mut().size();
    let actions = front.dispatch(Some(POLL)).map_err(surface_err)?;
    let keys = front.take_unhandled_keys();
    if front.window().close_requested() {
        return Ok(false);
    }
    let asked = asked(&mut front, openings).map_err(surface_err)?;
    std::mem::swap(front.ui_mut(), &mut app.ui);
    drop(front);
    let result = (|| {
        // what was pressed belongs to the window as it was drawn: before it is built anew
        app.actions(actions)?;
        if app.ui.size() != size {
            app.resized()?;
        }
        app.open_address(asked.as_deref())?;
        // Escape the widget tree did not use, and the shortcuts: back (S15).
        keys.into_iter().try_for_each(|key| app.key(key))?;
        app.poll()
    })();
    let mut front = window.borrow_mut();
    std::mem::swap(front.ui_mut(), &mut app.ui);
    result?;
    if let Some(text) = clipboard.0.borrow_mut().take() {
        front.offer_text(text).map_err(surface_err)?;
    }
    front.draw().map_err(surface_err)?;
    Ok(true)
}

fn main() -> ExitCode {
    // the same program is the helper that makes a user's picture, without rights
    if portrait::HELPER.is_helper() {
        return portrait::serve();
    }
    portrait::HELPER.here();
    let uri = std::env::var("ULTAR_OPEN_URI").ok();
    match parse(uri.as_deref(), std::env::args().skip(1)).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(AppError::Usage) => ExitCode::from(2),
        Err(e) => {
            // One line in the launcher's log: why the window went (never a value).
            eprintln!("ultar-settings: stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_uri_names_a_page() {
        assert_eq!(area_of_uri("settings://apps"), index_of("apps"));
        assert_eq!(area_of_uri("settings://apps/phone"), index_of("apps"));
        assert_eq!(area_of_uri("settings://nope"), None);
        assert_eq!(area_of_uri("files://apps"), None);
        assert_eq!(area_of_uri("settings://home"), index_of(HOME));
        assert_eq!(area_of_uri("settings://history"), index_of("history"));
    }

    /// The VM of the device run, 25 December 2026: the first call showed only "Sharing", the
    /// page came when the window was open already. The launcher names the area of the address
    /// once more on the command line (`[open] page_arg` of the manifest).
    #[test]
    fn a_window_starts_on_the_page_below_an_area() {
        let at = |uri: Option<&str>, args: &[&str]| {
            let o = parse(uri, args.iter().map(|a| (*a).to_owned())).unwrap();
            (o.area, o.page)
        };
        let [sharing, network, home] = ["sharing", "network", HOME].map(|a| index_of(a).unwrap());
        let (area, developer) = ("settings://sharing", "settings://sharing/developer");
        for args in [&[][..], &["--area", "sharing"]] {
            assert_eq!(at(Some(developer), args), (sharing, SubPage::Developer));
            assert_eq!(at(Some(area), args), (sharing, SubPage::None));
        }
        let other = at(Some(developer), &["--area", "network"]);
        assert_eq!(other, (network, SubPage::None));
        let vpn = at(Some("settings://network/vpn"), &["--area", "network"]);
        assert_eq!(vpn, (network, SubPage::NetVpn));
        assert_eq!(at(None, &[]), (home, SubPage::None));
    }
}
