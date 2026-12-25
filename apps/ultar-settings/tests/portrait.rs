//! A user's picture is made by a process apart: a file that breaks its reader is a damaged one,
//! the window says so and goes on. (A test of its own: the program of the helper is set once.)

mod common;

use common::*;
use ultar_apart::testkit::{StandIn, Start};
use ultar_bus::messages::account_local::{PictureInfo, UserKind};
use ultar_bus::messages::filepick::{Choice, Picked};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::portrait::{read, PortraitError, EDGE, HELPER, MAX_FILE};
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::LocalUser;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

fn png(edge: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, edge, edge);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    let pixels = vec![90; edge as usize * edge as usize * 3];
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("end");
    out
}

fn edge(png: &[u8]) -> u32 {
    let reader = png::Decoder::new(png).read_info().expect("a picture");
    reader.info().width
}

/// The person chooses `file` in Files as the picture of the only user.
fn choose(world: &Shared, app: &mut App, name: &str, file: Vec<u8>) {
    let node = app.view.node(Act::UserPicture(0)).expect("the button");
    click(app, node);
    let mut w = world.borrow_mut();
    let picker = &mut w.system.picker;
    let ticket = picker.asked.last().expect("asked").1.clone();
    let uri = format!("files://media-pictures/{name}");
    picker.files.push((uri.clone(), file));
    picker.answers.push(Picked {
        ticket,
        choice: Some(Choice {
            uri,
            path: format!("/data/ultar/areas/media-pictures/{name}"),
            name: name.into(),
        }),
        replace: false,
    });
    drop(w);
    app.poll().expect("poll");
}

#[test]
fn a_file_that_ends_its_reader_is_a_damaged_picture() {
    let folder = std::env::temp_dir().join(format!("ultar-portrait-{}", std::process::id()));
    let real = env!("CARGO_BIN_EXE_ultar-settings");
    let does = [Start::Dies, Start::Works, Start::Works, Start::Works];
    let helper = StandIn::new(&folder, real, &does).expect("a helper");
    HELPER.set(helper.program());
    let world = board_world(1, true);
    world.borrow_mut().system.users = Some(vec![LocalUser {
        name: "anas".into(),
        uid: 1000,
        display_name: "Anas".into(),
        kind: UserKind::Administrator,
        picture: PictureInfo::Initials,
        auto_login: false,
        current: true,
        can_sign_in: true,
    }]);
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "users");
    let sent = || world.borrow().system.accounts.pictures.clone();
    // the reader dies with the first one: the reason stands at the row, nothing is sent
    choose(&world, &mut app, "bad.png", png(400));
    let error = app.state.more.user_error.clone().expect("a reason");
    assert_eq!(error.1.key, "app.settings.users.picture.damaged");
    assert!(sent().is_empty());
    // the same window takes the next one
    choose(&world, &mut app, "good.png", png(400));
    assert!(app.state.more.user_error.is_none());
    assert_eq!(edge(&sent().last().expect("sent").1), EDGE);
    assert_eq!(helper.started().len(), 2);
    // each reason comes over
    assert_eq!(read(b"<svg/>"), Err(PortraitError::Unsupported));
    let good = png(8);
    let cut = &good[..good.len() / 2];
    assert_eq!(read(cut), Err(PortraitError::Damaged));
    assert_eq!(helper.started().len(), 4);
    let long = vec![0; MAX_FILE as usize + 1];
    assert_eq!(read(&long), Err(PortraitError::TooLarge));
    assert_eq!(helper.started().len(), 4, "too long to be asked");
    let _ = std::fs::remove_dir_all(folder);
}
