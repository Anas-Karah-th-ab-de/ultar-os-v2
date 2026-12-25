//! Every dialog of Settings keeps its title, fields and buttons off the edge of its card, on the
//! wide window and on a phone, in every language (found at the device, G1, 24.12.2026:
//! "Add user" stuck to it), and none of its texts is cut.

mod common;
mod groups_world;

use common::*;
use ultar_bus::messages::net::{LinkState, NetLink, NetState};
use ultar_i18n::Lang;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::{DialogPurpose, DialogState};
use ultar_settings::App;
use ultar_ui::audit::{self, Problem};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

/// The least space between anything in a dialog and the edge of its card.
const INSET: f32 = 16.0;

fn every_dialog() -> Vec<(&'static str, DialogPurpose)> {
    use DialogPurpose as P;
    vec![
        ("drivers", P::FirmwareUsb),
        ("accounts", P::ChangePassword),
        ("accounts", P::DeleteAccount),
        ("accounts", P::Qr),
        ("users", P::UserAdd),
        ("users", P::UserRemove(1)),
        ("users", P::UserPassword(0)),
        ("users", P::UserRename(0)),
        ("users", P::UserDelete(1)),
        ("mesh", P::MeshPairShow),
        ("mesh", P::MeshPairJoin),
        ("mesh", P::MeshUnpair),
        ("assistant", P::CloudKey),
        ("assistant", P::CloudClear),
        ("assistant", P::CloudAddress),
        ("assistant", P::FlowTrigger),
        ("foreign", P::ForeignRemove),
        ("wifi", P::WifiHidden),
        ("network", P::NetIpv4(0)),
        ("network", P::NetIpv6(0)),
        ("sharing", P::SshKey),
    ]
}

/// Every service answers, and one cable is plugged in.
fn world() -> Shared {
    let world = groups_world::world();
    world.borrow_mut().net = Some(NetState {
        wifi_present: true,
        wifi_on: true,
        ethernet: vec![NetLink {
            name: "eth0".into(),
            state: LinkState::Connected,
            ..NetLink::default()
        }],
        ..NetState::default()
    });
    world
}

/// Opens the dialog the way the app does after a click.
fn opened(app: &mut App, purpose: DialogPurpose) -> f32 {
    if purpose == DialogPurpose::WifiHidden {
        app.state.status.wifi.ask_hidden();
    }
    app.state.dialog = Some(DialogState {
        purpose,
        error: None,
    });
    ultar_settings::view::open_dialog(&mut app.ui, &app.state, &mut app.view).expect("opened");
    let inset = app.ui.dialog_inset();
    inset.unwrap_or_else(|| panic!("{purpose:?} did not open"))
}

#[test]
fn every_dialog_keeps_off_the_edge_of_its_card() {
    let world = world();
    let mut wrong: Vec<String> = Vec::new();
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for size in [content_size(1440.0, 900.0), Size::new(360.0, 760.0)] {
            for (area, purpose) in every_dialog() {
                let mut app = app(&world, lang, ThemeKind::Dark, size, area);
                let inset = opened(&mut app, purpose);
                let at = format!("{lang:?} {} {purpose:?}", size.w);
                if inset < INSET {
                    wrong.push(format!("{at}: {inset} points from the edge"));
                }
                let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui));
                let problems = audit::problems(&drawn);
                let cut = problems.iter().filter(|p| matches!(p, Problem::Cut { .. }));
                wrong.extend(cut.map(|p| format!("{at}: {p}")));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
