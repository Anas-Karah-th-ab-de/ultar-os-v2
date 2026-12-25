//! Settings › Mesh, driven by clicks: the switch, pairing in both directions, the page of
//! one device with its grants, and unpairing (docs/archiv/ui/mesh.md §2.1–2.3).

mod common;

use common::*;
use ultar_bus::messages::mesh::{DeviceKind, Grant, MeshState, PairJoin, Peer};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::mesh::FAKE_CODE;
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn peer(id: &str, name: &str, kind: DeviceKind, paired: bool) -> Peer {
    let mut peer = Peer::new(id, name, kind);
    peer.paired = paired;
    peer.reachable = true;
    peer.set_grants(vec![Grant::Handoff, Grant::Files, Grant::Clipboard]);
    peer
}

fn mesh(enabled: bool) -> MeshState {
    MeshState {
        enabled,
        id: "abcd2345efgh6789ijkl".into(),
        name: "ultar-pc".into(),
        peers: vec![
            peer("phone-id", "KM One", DeviceKind::Phone, true),
            peer("board-id", "lab-board", DeviceKind::Board, false),
        ],
    }
}

fn open(lang: Lang, state: Option<MeshState>) -> (Shared, App) {
    let world = board_world(1, true);
    world.borrow_mut().system.mesh.state = state;
    let app = app(
        &world,
        lang,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "mesh",
    );
    (world, app)
}

fn shown(app: &App) -> String {
    let mut out = String::new();
    let mut stack = vec![app.ui.root()];
    stack.extend(app.view.dialog);
    while let Some(n) = stack.pop() {
        if let Some(w) = app.ui.widget(n) {
            out.push_str(&format!("{w:?}\n"));
        }
        stack.extend(app.ui.children(n).iter().rev());
    }
    out
}

fn press(app: &mut App, act: Act) {
    let node = app
        .view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"));
    // as a person does: the page is scrolled to the row first (the assistant's page is
    // longer than the window)
    app.ui.scroll_into_view(node).unwrap();
    click(app, node);
}

fn last(world: &Shared) -> String {
    log(world).last().cloned().unwrap_or_default()
}

#[test]
fn without_the_service_the_page_says_so_and_off_shows_no_devices() {
    let (_, app) = open(Lang::En, None);
    assert!(shown(&app).contains("app.settings.mesh.unavailable"));
    assert!(app.view.node(Act::MeshToggle).is_none());

    let (world, mut app) = open(Lang::Ar, Some(mesh(false)));
    assert!(shown(&app).contains("app.settings.mesh.off"));
    assert!(app.view.node(Act::MeshPair).is_none());
    press(&mut app, Act::MeshToggle);
    assert_eq!(last(&world), "mesh.set_enabled true");
    let text = shown(&app);
    assert!(
        text.contains("KM One") && text.contains("lab-board"),
        "{text}"
    );
    assert!(text.contains("abcd2345efgh6789ijkl"));
}

#[test]
fn the_device_id_is_copied_and_a_shown_code_ends_when_the_device_is_paired() {
    let (world, mut app) = open(Lang::En, Some(mesh(true)));
    press(&mut app, Act::MeshCopy);
    let copied = world.borrow().out.clipboard.clone();
    assert_eq!(copied.as_deref(), Some("abcd2345efgh6789ijkl"));

    press(&mut app, Act::MeshPair);
    assert_eq!(last(&world), "mesh.pair_begin");
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::MeshPairShow));
    assert!(shown(&app).contains("482 913"), "the code in two groups");
    // the other device typed the code: the dialog closes by itself
    if let Some(m) = world.borrow_mut().system.mesh.state.as_mut() {
        m.peers[1].paired = true;
    }
    app.poll().unwrap();
    assert!(app.state.dialog.is_none());
    assert!(
        app.view.node(Act::MeshDevice(1)).is_some(),
        "now in the paired list"
    );
}

#[test]
fn a_nearby_device_is_paired_with_its_code_and_a_wrong_code_is_said() {
    let (world, mut app) = open(Lang::En, Some(mesh(true)));
    press(&mut app, Act::MeshNearPair(0));
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::MeshPairJoin)
    );
    let field = app.view.dialog_fields[0];
    click(&mut app, field);
    type_text(&mut app, "12ab");
    press(&mut app, Act::DialogOk);
    let error = app.state.dialog.as_ref().and_then(|d| d.error.clone());
    assert_eq!(
        error.map(|e| e.key),
        Some("app.settings.mesh.error.digits".into())
    );
    assert!(
        !last(&world).starts_with("mesh.pair_join"),
        "nothing was sent"
    );

    let field = app.view.dialog_fields[0];
    app.ui.set_text(field, "111111").unwrap();
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "mesh.pair_join board-id wrong");
    let error = app.state.dialog.as_ref().and_then(|d| d.error.clone());
    assert_eq!(
        error.map(|e| e.key),
        Some("app.settings.mesh.error.code".into())
    );

    let field = app.view.dialog_fields[0];
    app.ui.set_text(field, FAKE_CODE).unwrap();
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "mesh.pair_join board-id");
    assert!(app.state.dialog.is_none());
    assert!(app.view.node(Act::MeshNearPair(0)).is_none());
    assert!(app.view.node(Act::MeshDevice(1)).is_some());
}

#[test]
fn a_devices_rights_change_at_once_and_unpairing_asks_first() {
    let (world, mut app) = open(Lang::Ar, Some(mesh(true)));
    press(&mut app, Act::MeshDevice(0));
    assert_eq!(app.state.sub, SubPage::MeshDevice);
    for n in 0..8 {
        assert!(app.view.node(Act::MeshGrant(n)).is_some(), "grant {n}");
    }
    // the eighth switch lends the language model
    press(&mut app, Act::MeshGrant(7));
    assert_eq!(
        last(&world),
        "mesh.set_grants phone-id [Handoff, Files, Clipboard, Model]"
    );
    press(&mut app, Act::MeshGrant(1));
    assert_eq!(
        last(&world),
        "mesh.set_grants phone-id [Handoff, Clipboard, Model]"
    );

    press(&mut app, Act::MeshUnpair);
    assert_eq!(
        last(&world),
        "mesh.set_grants phone-id [Handoff, Clipboard, Model]"
    );
    press(&mut app, Act::DialogCancel);
    assert_eq!(
        app.state.sub,
        SubPage::MeshDevice,
        "cancel keeps the device"
    );
    press(&mut app, Act::MeshUnpair);
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "mesh.unpair phone-id");
    assert_eq!(app.state.sub, SubPage::None, "back on the mesh page");
    assert!(!shown(&app).contains("KM One"));

    press(&mut app, Act::MeshToggle);
    assert_eq!(last(&world), "mesh.set_enabled false");
}

#[test]
fn calls_and_sound_are_off_after_pairing_and_the_ninth_switch_turns_them_on() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let (world, mut app) = open(lang, Some(mesh(true)));
        press(&mut app, Act::MeshDevice(0));
        assert!(app.view.node(Act::MeshGrant(8)).is_some(), "{lang:?}");
        assert!(app.view.node(Act::MeshGrant(9)).is_none());
        // Off to begin with: the paired device may not call, play or mirror here.
        let peer = world.borrow().system.mesh.state.clone().unwrap().peers[0].clone();
        assert!(!peer.grants().contains(&Grant::Call));
        press(&mut app, Act::MeshGrant(8));
        assert_eq!(
            last(&world),
            "mesh.set_grants phone-id [Handoff, Files, Clipboard, Call]",
            "{lang:?}"
        );
        press(&mut app, Act::MeshGrant(8));
        assert_eq!(
            last(&world),
            "mesh.set_grants phone-id [Handoff, Files, Clipboard]",
            "{lang:?}"
        );
    }
}

#[test]
fn every_text_of_the_page_exists_in_all_three_languages() {
    let read = |lang: &str| {
        let file = format!("apps/ultar-settings/locales/{lang}.ftl");
        std::fs::read_to_string(repo().join(file)).unwrap()
    };
    let keys = |text: &str| -> Vec<String> {
        let lines = text.lines().filter_map(|l| l.split(" = ").next());
        let ours =
            |k: &&str| k.starts_with("app.settings.mesh.") || k.starts_with("app.settings.cloud.");
        let mesh = lines.filter(ours);
        mesh.map(str::to_owned).collect()
    };
    let english = keys(&read("en"));
    assert!(english.len() > 40);
    assert_eq!(keys(&read("ar")), english);
    assert_eq!(keys(&read("de")), english);
}

fn cloud() -> ultar_bus::messages::llm_cloud::CloudState {
    use ultar_bus::messages::llm_cloud::{CloudState, ProviderInfo};
    let provider = |id: &str, name: &str, needs_endpoint| ProviderInfo {
        id: id.into(),
        name: name.into(),
        needs_endpoint,
    };
    CloudState {
        provider: "claude".into(),
        providers: vec![
            provider("claude", "Claude", false),
            provider("compatible", "OpenAI-compatible", true),
        ],
        ..CloudState::default()
    }
}

/// Chooses the option `index` of the select behind `act`.
fn choose(app: &mut App, act: Act, index: usize) {
    let node = app
        .view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"));
    let kind = ultar_ui::event::ActionKind::Selected(index);
    app.actions(vec![ultar_ui::event::Action { node, kind }])
        .unwrap();
}

fn type_in_dialog(app: &mut App, text: &str) {
    let field = app.view.dialog_fields[0];
    app.ui.set_text(field, text).unwrap();
    press(app, Act::DialogOk);
}

fn dialog_error(app: &App) -> Option<String> {
    let error = app.state.dialog.as_ref().and_then(|d| d.error.clone());
    error.map(|e| e.key)
}

#[test]
fn the_key_of_the_cloud_model_goes_in_hidden_and_is_never_shown() {
    let world = board_world(1, true);
    // a device without the cloud-model service shows no such section
    let size = content_size(1440.0, 900.0);
    let plain = app(&world, Lang::En, ThemeKind::Dark, size, "assistant");
    assert!(plain.view.node(Act::CloudKey).is_none());
    world.borrow_mut().system.cloud = Some(cloud());
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "assistant");
    let text = shown(&app);
    assert!(
        text.contains("app.settings.cloud.leaves"),
        "says what leaves the device"
    );
    assert!(text.contains("app.settings.cloud.cost"), "says who bills");
    // the order of the four ways, with the mark on the one in use: no key, so the fixed commands
    assert_eq!(text.matches("app.settings.cloud.order.now").count(), 1);
    assert_eq!(
        app.state.status.helper.brain,
        Some(ultar_bus::messages::agent::Brain::Minimal)
    );
    assert!(
        app.view.node(Act::CloudClear).is_none(),
        "nothing to forget yet"
    );
    assert!(
        app.view.node(Act::CloudModel).is_none(),
        "no models before a key"
    );

    press(&mut app, Act::CloudKey);
    type_in_dialog(&mut app, "two words");
    let invalid = Some("app.settings.cloud.error.invalid".to_owned());
    assert_eq!(dialog_error(&app), invalid);
    // a key the provider refuses is said and not stored
    type_in_dialog(&mut app, ultar_settings::service::cloud::REFUSED_KEY);
    let refused = Some("app.settings.cloud.error.refused".to_owned());
    assert_eq!(dialog_error(&app), refused);
    assert!(!world.borrow().system.cloud.as_ref().unwrap().configured);
    type_in_dialog(&mut app, "sk-secret-123");
    assert!(app.state.dialog.is_none());
    assert_eq!(last(&world), "llmcloud.set_key (13 characters)");
    let text = shown(&app);
    assert!(
        text.contains("app.settings.cloud.on") && !text.contains("sk-secret"),
        "{text}"
    );
    let cloud = Some(ultar_bus::messages::agent::Brain::Cloud);
    assert_eq!(app.state.status.helper.brain, cloud);

    press(&mut app, Act::CloudClear);
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "llmcloud.clear_key");
    assert!(shown(&app).contains("app.settings.cloud.off"));
}

#[test]
fn the_person_chooses_the_model_and_a_server_of_their_own() {
    let world = board_world(1, true);
    world.borrow_mut().system.cloud = Some(cloud());
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "assistant");
    press(&mut app, Act::CloudKey);
    type_in_dialog(&mut app, "sk-secret-123");
    assert!(
        app.view.node(Act::CloudModel).is_some(),
        "the provider's models are offered"
    );
    choose(&mut app, Act::CloudModel, 0);
    assert_eq!(
        last(&world),
        "llmcloud.configure (\"claude\", \"\", \"model-big\")"
    );
    assert!(
        world.borrow().system.cloud.as_ref().unwrap().configured,
        "the key stays"
    );

    // a server of one's own asks for its address; only https, and the key is forgotten
    assert!(app.view.node(Act::CloudAddress).is_none());
    choose(&mut app, Act::CloudProvider, 1);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::CloudAddress)
    );
    type_in_dialog(&mut app, "http://example.org");
    let invalid = Some("app.settings.cloud.error.invalid".to_owned());
    assert_eq!(dialog_error(&app), invalid);
    type_in_dialog(&mut app, "https://llm.example.org");
    assert!(app.state.dialog.is_none());
    let now = world.borrow().system.cloud.clone().unwrap();
    assert_eq!(
        (now.provider.as_str(), now.configured),
        ("compatible", false)
    );
    assert!(shown(&app).contains("https://llm.example.org"));
    assert!(app.view.node(Act::CloudAddress).is_some());
    // back to the provider with a fixed address: at once, without a dialog
    choose(&mut app, Act::CloudProvider, 0);
    assert!(app.state.dialog.is_none());
    assert_eq!(
        world.borrow().system.cloud.as_ref().unwrap().provider,
        "claude"
    );
}

#[test]
fn a_devices_page_goes_back_by_escape_and_alt_arrow() {
    let (_, mut app) = open(Lang::Ar, Some(mesh(true)));
    press(&mut app, Act::MeshDevice(0));
    assert_eq!(app.state.sub, SubPage::MeshDevice);
    key(&mut app, ultar_ui::event::Key::Escape);
    assert_eq!(app.state.sub, SubPage::None, "Escape");
    press(&mut app, Act::MeshDevice(0));
    // Arabic: the start edge is on the right.
    alt_key(&mut app, ultar_ui::event::Key::ArrowLeft);
    assert_eq!(
        app.state.sub,
        SubPage::MeshDevice,
        "Alt+Left is the end edge"
    );
    alt_key(&mut app, ultar_ui::event::Key::ArrowRight);
    assert_eq!(app.state.sub, SubPage::None, "Alt+Right");
}

/// Devices as cards (UI plan §3.4 "Verbund"): this device is marked, each paired device
/// shows its state and what it may do here as labels; "end-to-end encrypted" only where the
/// mesh proves it (paired and connected over its channel) – never for a device away.
#[test]
fn devices_are_cards_with_their_rights_and_encryption_only_where_proven() {
    use ultar_settings::view::mesh_cards::labels;
    let mut state = mesh(true);
    let mut away = peer("tab-id", "Tab", DeviceKind::Tablet, true);
    away.reachable = false;
    away.set_grants(vec![Grant::Model, Grant::Control]);
    state.peers.push(away.clone());
    let (_, app) = open(Lang::Ar, Some(state));
    let text = shown(&app);
    for wanted in [
        "app.settings.mesh.this",
        "app.settings.mesh.state.connected",
        "app.settings.mesh.state.away",
        "app.settings.mesh.label.files",
        "app.settings.mesh.label.clipboard",
        "app.settings.mesh.label.model",
        "app.settings.mesh.label.control",
    ] {
        assert!(text.contains(wanted), "{wanted}");
    }
    assert_eq!(
        text.matches("app.settings.mesh.e2e").count(),
        1,
        "only KM One"
    );
    let words = |p: &Peer| -> Vec<String> { labels(p).into_iter().map(|l| l.0).collect() };
    let phone = peer("phone-id", "KM One", DeviceKind::Phone, true);
    assert_eq!(
        words(&phone),
        [
            "app.settings.mesh.state.connected",
            "app.settings.mesh.e2e",
            "app.settings.mesh.label.files",
            "app.settings.mesh.label.clipboard",
        ]
    );
    assert!(!words(&away).contains(&"app.settings.mesh.e2e".to_owned()));
    let stranger = peer("x", "x", DeviceKind::Other, false);
    assert!(!words(&stranger).contains(&"app.settings.mesh.e2e".to_owned()));
}

/// Reference pictures of the device cards and of one device's page with its labels:
/// Arabic and English, dark and light (`ULTAR_UPDATE_SNAPSHOTS=1` writes them).
#[test]
fn the_device_cards_look_as_designed() {
    let dir = repo().join("apps/ultar-settings/tests/snapshots");
    let set = ultar_ui::snapshot::Snapshots::new(dir);
    let mut problems = Vec::new();
    for lang in [Lang::Ar, Lang::En] {
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let world = board_world(1, true);
            let mut state = mesh(true);
            let mut away = peer("tab-id", "Tab", DeviceKind::Tablet, true);
            away.reachable = false;
            away.set_grants(vec![Grant::Model, Grant::Control, Grant::Compute]);
            state.peers.push(away);
            world.borrow_mut().system.mesh.state = Some(state);
            let size = content_size(1440.0, 900.0);
            let mut cards = app(&world, lang, theme, size, "mesh");
            if let Err(e) = set.assert_ui("mesh-cards", &mut cards.ui) {
                problems.push(format!("cards {lang:?} {theme:?}: {e}"));
            }
            // the device's page, built straight from the state (a click would take the
            // theme stored in the fake world instead of the variant asked for)
            cards.state.status.mesh.device = Some("phone-id".into());
            cards.state.sub = SubPage::MeshDevice;
            ultar_settings::view::build(&mut cards.ui, &cards.state, &mut cards.view)
                .expect("build");
            if let Err(e) = set.assert_ui("mesh-device", &mut cards.ui) {
                problems.push(format!("device {lang:?} {theme:?}: {e}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

fn scanned(device: &str) -> PairJoin {
    PairJoin {
        device: device.into(),
        code: FAKE_CODE.into(),
    }
}

fn joins(world: &Shared) -> usize {
    let lines = log(world);
    lines
        .iter()
        .filter(|l| l.starts_with("mesh.pair_join"))
        .count()
}

/// The camera read a pairing QR code (a TV box shows one): Settings opens the dialog for
/// exactly that device with the code in the field. Nothing is paired until the person
/// confirms, and cancelling pairs nothing.
#[test]
fn a_scanned_code_fills_the_dialog_and_pairs_only_when_the_person_confirms() {
    let (world, mut app) = open(Lang::De, Some(mesh(true)));
    app.offer_pairing(scanned("board-id")).unwrap();
    let purpose = |app: &App| app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose(&app), Some(DialogPurpose::MeshPairJoin));
    let text = shown(&app);
    assert!(text.contains("app.settings.mesh.scan.text"), "{text}");
    let field = app.view.dialog_fields[0];
    assert_eq!(app.ui.text(field).ok(), Some(FAKE_CODE));
    assert_eq!(joins(&world), 0, "reading a code pairs nothing");

    press(&mut app, Act::DialogCancel);
    assert_eq!(purpose(&app), None);
    app.poll().unwrap();
    assert_eq!(purpose(&app), None, "a cancelled code does not come back");
    assert_eq!(joins(&world), 0);

    app.offer_pairing(scanned("board-id")).unwrap();
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "mesh.pair_join board-id");
    assert!(app.state.dialog.is_none());
    assert!(app.view.node(Act::MeshDevice(1)).is_some(), "now paired");
    // a code typed for another device afterwards starts with an empty field
    assert_eq!(app.state.status.mesh.scanned, None);
}

/// The device of a scanned code is not in reach yet, or the mesh is off: the page says what
/// it waits for, and the dialog opens by itself once the device is there. A code for a
/// device that never comes is dropped; one for a device already paired pairs nothing.
#[test]
fn a_scanned_code_waits_for_its_device_and_ends_by_itself() {
    let (world, mut app) = open(Lang::Ar, Some(mesh(false)));
    app.offer_pairing(scanned("tvbox2345tvbox2345tv")).unwrap();
    assert!(shown(&app).contains("app.settings.mesh.scan.off"));
    press(&mut app, Act::MeshToggle);
    assert!(shown(&app).contains("app.settings.mesh.scan.waiting"));
    assert!(app.state.dialog.is_none());
    if let Some(m) = world.borrow_mut().system.mesh.state.as_mut() {
        let tv = peer("tvbox2345tvbox2345tv", "Ultar TV", DeviceKind::Tv, false);
        m.peers.push(tv);
    }
    app.poll().unwrap();
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::MeshPairJoin));
    assert!(shown(&app).contains("Ultar TV"));
    assert!(!shown(&app).contains("app.settings.mesh.scan.waiting"));
    press(&mut app, Act::DialogCancel);

    // already paired: nothing to ask
    app.offer_pairing(scanned("phone-id")).unwrap();
    assert!(app.state.dialog.is_none());
    assert_eq!(app.state.status.mesh.offer, None);

    // never in reach: the wait ends after the time a code is valid
    app.offer_pairing(scanned("gone2345gone2345gone")).unwrap();
    let wait = ultar_settings::state::mesh::OFFER_WAIT + std::time::Duration::from_secs(1);
    let late = std::time::Instant::now() + wait;
    let out = ultar_settings::update::poll_pairing(&mut app.state, late);
    assert!(out.is_some_and(|o| o.toast.is_some()));
    assert_eq!(app.state.status.mesh.offer, None);
    assert_eq!(joins(&world), 0);
}

/// OFFEN-PLAN 6.13 (b): the camera reads a pairing code while Settings is open on another page:
/// the mesh page opens and asks about exactly that device; an unknown address changes nothing.
#[test]
fn an_address_asked_for_while_settings_runs_opens_its_page() {
    let world = board_world(1, true);
    world.borrow_mut().system.mesh.state = Some(mesh(true));
    let size = Size::new(1180.0, 760.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "sound");
    let area = |id: &str| ultar_settings::areas::index_of(id).unwrap();
    app.open_address(None).unwrap();
    app.open_address(Some("settings://nowhere")).unwrap();
    app.open_address(Some("https://example.org/")).unwrap();
    assert_eq!(app.state.area, area("sound"));
    app.open_address(Some("settings://wifi")).unwrap();
    assert_eq!(app.state.area, area("wifi"));
    let link = "settings://mesh/pair?device=abcd2345efgh6723ijkl&code=123456";
    assert!(PairJoin::from_link(link).is_some());
    app.open_address(Some(link)).unwrap();
    assert_eq!(app.state.area, area("mesh"));
    let offered = app
        .state
        .status
        .mesh
        .offer
        .as_ref()
        .map(|(join, _)| join.clone());
    assert_eq!(offered, PairJoin::from_link(link));
}
