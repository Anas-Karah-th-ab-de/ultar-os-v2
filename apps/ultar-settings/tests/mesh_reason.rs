//! Settings › Mesh with the relay and the reason of a refused device (board
//! *SettingsMeshReason*, OFFEN-PLAN 6.3c) and the pairing dialog with its QR code (board
//! *MeshPairQR*, OFFEN-PLAN 6.13 a). The QR code is read back from the rendered picture with a
//! QR reader: it must be the pairing link of this device and the code shown beside it.

mod common;

use common::*;
use ultar_bus::messages::mesh::{
    DeviceKind, Grant, MeshState, PairJoin, Peer, RefusalReason, Refused, RelayState, RelayStatus,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::mesh::FAKE_CODE;
use ultar_settings::state::DialogPurpose;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

/// A well-formed device id (20 letters a–z and digits 2–7, as `PairJoin::from_link` reads it).
const OWN_ID: &str = "kmqr7xw4bnd2hz5te3pa";

fn peer(id: &str, name: &str, kind: DeviceKind, paired: bool) -> Peer {
    let mut peer = Peer::new(id, name, kind);
    peer.paired = paired;
    peer.reachable = true;
    peer.set_grants(vec![Grant::Handoff, Grant::Files]);
    peer
}

/// The board's devices: KM One and beelink paired (beelink over the relay), ultar-office paired once but refused by the mesh
/// (so not paired in `mesh.state`), lab-board only in reach.
fn mesh() -> MeshState {
    MeshState {
        enabled: true,
        id: OWN_ID.into(),
        name: "ultar-pc".into(),
        peers: vec![
            peer("phone-id", "KM One", DeviceKind::Phone, true),
            peer("server-id", "beelink", DeviceKind::Server, true),
            peer("office-id", "ultar-office", DeviceKind::Desktop, false),
            peer("board-id", "lab-board", DeviceKind::Board, false),
        ],
    }
}

fn open(relay: Option<RelayStatus>, theme: ThemeKind, lang: Lang) -> (Shared, App) {
    let world = board_world(1, true);
    world.borrow_mut().system.mesh.state = Some(mesh());
    world.borrow_mut().system.mesh.relay = relay;
    let app = app(&world, lang, theme, content_size(1440.0, 900.0), "mesh");
    (world, app)
}

fn refused_for(relay: RelayState, reason: RefusalReason, days: u32) -> Option<RelayStatus> {
    Some(RelayStatus {
        relay,
        refused: vec![Refused {
            device: "office-id".into(),
            reason,
            days,
        }],
        relayed: vec!["server-id".into()],
    })
}

/// The board's case: ultar-office's certificate ended three days ago.
fn refused(relay: RelayState) -> Option<RelayStatus> {
    refused_for(relay, RefusalReason::Expired, 3)
}

fn press(app: &mut App, act: Act) {
    let id = app.view.node(act).unwrap();
    click(app, id);
}

fn texts(app: &mut App) -> String {
    let tr = app.ui.translator().clone();
    app.ui
        .a11y_tree()
        .iter()
        .map(|n| n.describe(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_relay_is_a_row_and_a_refused_device_says_why() {
    let (_, mut app) = open(refused(RelayState::Online), ThemeKind::Dark, Lang::En);
    let t = texts(&mut app);
    assert!(
        t.contains("Route over the internet") && t.contains("Connected via relay"),
        "{t}"
    );
    assert!(
        t.contains("never what they say"),
        "the relay sees no content: {t}"
    );
    assert!(
        t.contains("Refused: the device's certificate expired 3 days ago (it holds 90 days)"),
        "{t}"
    );
    // the way to a device: beelink over the relay, KM One not (counter-check)
    assert!(t.contains("Via relay"), "{t}");
    assert!(t.contains("connected via the relay"), "{t}");
    assert_eq!(t.matches("Via relay").count(), 1, "only beelink: {t}");
    assert!(t.contains("Pair again with ultar-office"), "{t}");
    // the refused device is not offered again among the devices in reach: one button for it
    let for_office = app
        .view
        .entries()
        .into_iter()
        .filter(|(_, a)| *a == Act::MeshNearPair(0))
        .count();
    assert_eq!(for_office, 1);
    assert!(
        app.view.node(Act::MeshNearPair(1)).is_some(),
        "lab-board in reach"
    );
    // every state of the relay has its words
    for state in [
        RelayState::Offline,
        RelayState::NoToken,
        RelayState::NoBinding,
        RelayState::TokenRefused,
        RelayState::BindingRefused,
    ] {
        let (_, mut app) = open(refused(state), ThemeKind::Light, Lang::Ar);
        let t = texts(&mut app);
        assert!(t.contains("الطريق عبر الإنترنت"), "{state:?}");
        assert!(!t.contains("app.settings.mesh"), "a key without text: {t}");
    }
}

/// VM, 25.12.2026: the only paired device was refused, and the page said that none was ever paired.
#[test]
fn the_only_paired_device_says_why_it_is_refused() {
    let world = board_world(1, true);
    let mut only = mesh();
    only.peers.retain(|p| p.id == "office-id");
    world.borrow_mut().system.mesh.state = Some(only);
    world.borrow_mut().system.mesh.relay =
        refused_for(RelayState::NoToken, RefusalReason::Withdrawn, 0);
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "mesh");
    let t = texts(&mut app);
    assert!(
        t.contains("Refused:") && t.contains("Pair again with ultar-office"),
        "{t}"
    );
    assert!(!t.contains("No device is paired yet"), "{t}");
}

/// A refused device has no page of its own: "Remove" on its card unpairs it, in reach or not, and
/// only after the question.
#[test]
fn a_refused_device_is_removed_from_its_card() {
    for away in [false, true] {
        let world = board_world(1, true);
        let mut only = mesh();
        only.peers.retain(|p| p.id == "office-id");
        only.peers[0].paired = away;
        only.peers[0].reachable = !away;
        world.borrow_mut().system.mesh.state = Some(only);
        world.borrow_mut().system.mesh.relay =
            refused_for(RelayState::Online, RefusalReason::Withdrawn, 0);
        let size = content_size(1440.0, 900.0);
        let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "mesh");
        assert!(texts(&mut app).contains("Remove ultar-office"));
        press(&mut app, Act::MeshForget(0));
        assert!(texts(&mut app).contains("ultar-office is forgotten"));
        press(&mut app, Act::DialogCancel);
        assert!(!log(&world).iter().any(|l| l.starts_with("mesh.unpair")));
        press(&mut app, Act::MeshForget(0));
        press(&mut app, Act::DialogOk);
        assert_eq!(
            log(&world).last().map(String::as_str),
            Some("mesh.unpair office-id")
        );
        assert!(!texts(&mut app).contains("Remove ultar-office"));
    }
}

#[test]
fn counter_check_without_a_relay_nothing_is_said_and_the_device_is_in_reach() {
    let (_, mut app) = open(None, ThemeKind::Dark, Lang::En);
    let t = texts(&mut app);
    assert!(!t.contains("Route over the internet"));
    assert!(!t.contains("Refused"));
    assert!(t.contains("ultar-office"), "listed as a nearby device");
    // a relay that this device does not use is not shown either
    let none = Some(RelayStatus::default());
    let (_, mut app) = open(none, ThemeKind::Dark, Lang::En);
    assert!(!texts(&mut app).contains("Route over the internet"));
}

#[test]
fn mesh_near_pair_on_a_refused_device_opens_the_code_dialog_for_it() {
    let (world, mut app) = open(refused(RelayState::Online), ThemeKind::Dark, Lang::En);
    // ultar-office is the first device in reach (index 0 of `near`)
    let node = app.view.node(Act::MeshNearPair(0)).expect("Pair again");
    app.ui.scroll_into_view(node).unwrap();
    click(&mut app, node);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::MeshPairJoin)
    );
    assert_eq!(app.state.status.mesh.join.as_deref(), Some("office-id"));
    assert!(texts(&mut app).contains("ultar-office"));
    // nothing is paired before the code is confirmed
    assert!(!log(&world).iter().any(|l| l.starts_with("mesh.pair_join")));
}

/// The first QR code in the rendered window, read with a QR reader.
fn read_qr(app: &mut App) -> Option<String> {
    let canvas = ultar_ui::snapshot::render(&mut app.ui).expect("render");
    let (w, h) = (canvas.width() as usize, canvas.height() as usize);
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        let c = canvas
            .pixel(x as i32, y as i32)
            .unwrap_or(ultar_ui::Color::rgb(255, 255, 255));
        ((u16::from(c.r) * 3 + u16::from(c.g) * 6 + u16::from(c.b)) / 10) as u8
    });
    image
        .detect_grids()
        .into_iter()
        .find_map(|g| g.decode().ok().map(|(_, text)| text))
}

#[test]
fn the_pairing_dialog_shows_a_real_qr_code_of_its_link_and_the_digits() {
    for (theme, lang) in [(ThemeKind::Dark, Lang::Ar), (ThemeKind::Light, Lang::En)] {
        let (world, mut app) = open(None, theme, lang);
        // counter-check: no code in the window before the dialog
        assert_eq!(read_qr(&mut app), None);
        let node = app.view.node(Act::MeshPair).unwrap();
        click(&mut app, node);
        assert_eq!(last(&world), "mesh.pair_begin");
        let Some(text) = read_qr(&mut app) else {
            let out = std::env::temp_dir().join(format!("mesh-pair-qr-{lang:?}.png"));
            write_png(&out, &mut app.ui);
            panic!(
                "no readable QR code in the dialog (picture: {})",
                out.display()
            );
        };
        let join = PairJoin::from_link(&text).expect("the pairing link");
        assert_eq!(join.device, OWN_ID);
        assert_eq!(join.code, FAKE_CODE);
        assert!(texts(&mut app).contains("482 913"), "the digits beside it");
    }
}

#[test]
fn mesh_pair_scan_on_a_phone_opens_the_camera_and_pairs_nothing() {
    let world = board_world(1, true);
    world.borrow_mut().system.mesh.state = Some(mesh());
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Light,
        content_size(360.0, 800.0),
        "mesh",
    );
    let node = app.view.node(Act::MeshPair).expect("pair on the phone");
    app.ui.scroll_into_view(node).unwrap();
    click(&mut app, node);
    // the phone shows the code too, and the way to read the other one
    assert!(
        read_qr(&mut app).is_some(),
        "a readable QR code on the phone"
    );
    let scan = app
        .view
        .node(Act::MeshScan)
        .expect("scan button on the phone");
    click(&mut app, scan);
    assert_eq!(last(&world), "launcher.start camera");
    assert!(
        app.state.dialog.is_none(),
        "this device's code is no longer needed"
    );
    assert!(!log(&world).iter().any(|l| l.starts_with("mesh.pair_join")));
    // counter-check: the wide dialog has no scan button (board MeshPairQR)
    let (_, mut wide) = open(None, ThemeKind::Dark, Lang::Ar);
    let node = wide.view.node(Act::MeshPair).unwrap();
    click(&mut wide, node);
    assert!(wide.view.node(Act::MeshScan).is_none());
}

/// Each reason the mesh names has its own words in every language (board
/// *SettingsMeshReason*: expired with the days, withdrawn, another key, signature).
#[test]
fn every_reason_has_its_words_and_the_board_text_in_arabic() {
    let cases = [
        (
            RefusalReason::Expired,
            3,
            "انتهت شهادة الجهاز قبل 3 أيام (تصلح 90 يوماً)",
        ),
        (RefusalReason::Expired, 1, "انتهت شهادة الجهاز قبل يوم واحد"),
        (RefusalReason::Withdrawn, 0, "أُلغي الإقران على الجهاز الآخر"),
        (RefusalReason::OtherDevice, 0, "تغيّر مفتاح الجهاز الآخر"),
        (RefusalReason::Signature, 0, "توقيع شهادة الجهاز غير صالح"),
    ];
    for (reason, days, words) in cases {
        let (_, mut app) = open(
            refused_for(RelayState::Online, reason, days),
            ThemeKind::Dark,
            Lang::Ar,
        );
        let t = texts(&mut app);
        assert!(t.contains(words), "{reason:?}: {t}");
        assert!(t.contains("عبر الوسيط"), "beelink over the relay: {t}");
        assert!(!t.contains("app.settings.mesh"), "a key without text: {t}");
        for lang in [Lang::En, Lang::De] {
            let (_, mut app) = open(
                refused_for(RelayState::Online, reason, days),
                ThemeKind::Light,
                lang,
            );
            let t = texts(&mut app);
            assert!(!t.contains("app.settings.mesh"), "{lang:?}: {t}");
        }
    }
}

/// A device refused and no longer in reach stays shown with its reason (the mesh keeps it),
/// not as a paired device; "Pair again" waits until it is in reach.
#[test]
fn a_refused_device_out_of_reach_keeps_its_reason_and_is_not_paired() {
    let world = board_world(1, true);
    let mut state = mesh();
    // as the mesh says it after the link ended: paired, not reachable
    let office = state
        .peers
        .iter_mut()
        .find(|p| p.id == "office-id")
        .unwrap();
    office.paired = true;
    office.reachable = false;
    world.borrow_mut().system.mesh.state = Some(state);
    let relay = refused_for(RelayState::Online, RefusalReason::Withdrawn, 0);
    world.borrow_mut().system.mesh.relay = relay;
    let mut app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "mesh",
    );
    let t = texts(&mut app);
    assert!(
        t.contains("the pairing was removed on the other device"),
        "{t}"
    );
    assert!(t.contains("Not in reach now"), "{t}");
    assert_eq!(
        app.state.status.mesh.paired().len(),
        2,
        "KM One and beelink"
    );
    // counter-check: without the reason it is an ordinary paired device again
    world.borrow_mut().system.mesh.relay = None;
    let mut plain = app_with(&world, Lang::En);
    assert_eq!(plain.state.status.mesh.paired().len(), 3);
    assert!(!texts(&mut plain).contains("Not in reach now"));
}

fn app_with(world: &Shared, lang: Lang) -> App {
    app(
        world,
        lang,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "mesh",
    )
}

/// The code is shown in two groups ("482 913"); typed that way, or in the digits of an Arabic
/// keyboard, it pairs as well.
#[test]
fn a_code_is_taken_the_way_the_other_device_shows_it() {
    let arabic = |c: char| c.to_digit(10).and_then(|d| char::from_u32(0x0660 + d));
    let gap = format!("{} {}", &FAKE_CODE[..3], &FAKE_CODE[3..]);
    let native: String = gap.chars().map(|c| arabic(c).unwrap_or(c)).collect();
    for typed in [gap, native] {
        let (world, mut app) = open(None, ThemeKind::Dark, Lang::Ar);
        press(&mut app, Act::MeshNearPair(1));
        let field = app.view.dialog_fields[0];
        app.ui.set_text(field, &typed).unwrap();
        press(&mut app, Act::DialogOk);
        assert_eq!(last(&world), "mesh.pair_join board-id", "{typed}");
        assert!(app.state.dialog.is_none(), "{typed}");
    }
}

/// Where the number goes on the other device: its list of nearby devices has this one by its name.
/// "Pair a device" over there only shows a second code (two installed devices, 2026-12-25).
#[test]
fn the_shown_code_says_where_the_other_device_takes_it() {
    let (_, mut app) = open(None, ThemeKind::Dark, Lang::En);
    press(&mut app, Act::MeshPair);
    let t = texts(&mut app);
    assert!(
        t.contains("choose “ultar-pc” there under Settings › Mesh › Nearby devices"),
        "{t}"
    );
}
