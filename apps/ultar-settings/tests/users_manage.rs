//! Settings › Users manages every user through the account service, which asks for the
//! administrator in the system dialog itself: administrator or standard (never the last
//! administrator), the shown name, the picture (chosen in Files, checked and made small
//! here), removing with the files kept or – after a second question – deleted, and a user
//! the credential store forgot ("cannot sign in": removing only). A refusal shows where the
//! person acted.

mod common;

use common::*;
use ultar_bus::messages::account_local::{PictureInfo, UserKind, MAX_PICTURE_BYTES};
use ultar_bus::messages::filepick::{Choice, Picked, Purpose};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::LocalUser;
use ultar_settings::state::DialogPurpose;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

fn user(name: &str, uid: u32, kind: UserKind, current: bool) -> LocalUser {
    LocalUser {
        name: name.into(),
        uid,
        display_name: format!("{name} display"),
        kind,
        picture: PictureInfo::Initials,
        auto_login: false,
        current,
        can_sign_in: true,
    }
}

/// anas (administrator, signed in) and leila (standard).
fn world() -> Shared {
    let world = board_world(1, true);
    world.borrow_mut().system.users = Some(vec![
        user("anas", 1000, UserKind::Administrator, true),
        user("leila", 1001, UserKind::Standard, false),
    ]);
    world
}

fn page(world: &Shared, lang: Lang) -> App {
    let size = content_size(1440.0, 900.0);
    app(world, lang, ThemeKind::Dark, size, "users")
}

fn texts(app: &mut App) -> Vec<String> {
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator().clone();
    tree.iter()
        .flat_map(|n| [n.name.clone(), n.value.clone(), n.description.clone()])
        .flatten()
        .map(|l| l.resolve(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn shows(app: &mut App, text: &str) -> bool {
    texts(app).iter().any(|t| t.contains(text))
}

fn disabled(app: &mut App, act: Act) -> bool {
    let id = app.view.node(act).expect("node");
    app.ui.is_disabled(id)
}

fn press(app: &mut App, act: Act) {
    let node = app.view.node(act).expect("node");
    click(app, node);
}

/// Replaces the text of the dialog's first field.
fn retype(app: &mut App, text: &str) {
    press(app, Act::DialogField(0));
    key(app, Key::End);
    for _ in 0..64 {
        key(app, Key::Backspace);
    }
    type_text(app, text);
}

fn last_call(world: &Shared) -> String {
    log(world).last().cloned().unwrap_or_default()
}

#[test]
fn administrator_or_standard_goes_to_the_account_service_and_one_always_stays() {
    let world = world();
    let mut app = page(&world, Lang::En);
    // anas is the only administrator: the switch cannot take it away.
    assert!(disabled(&mut app, Act::UserAdmin(0)));
    assert!(!disabled(&mut app, Act::UserAdmin(1)));
    press(&mut app, Act::UserAdmin(1));
    assert_eq!(last_call(&world), "account.user_kind leila administrator");
    assert_eq!(app.state.more.users[1].kind, UserKind::Administrator);
    assert!(!disabled(&mut app, Act::UserAdmin(0)), "two administrators");
    // The system dialog was cancelled: the switch shows the old state, the reason stands
    // at leila's row.
    world.borrow_mut().refuse = Some(Text::key("accountd.refused.not_authorized"));
    press(&mut app, Act::UserAdmin(1));
    assert_eq!(last_call(&world), "account.user_kind leila standard");
    assert_eq!(app.state.more.users[1].kind, UserKind::Administrator);
    assert!(shows(&mut app, "No administrator confirmed this change."));
    let error = app.state.more.user_error.clone().expect("error at the row");
    assert_eq!(error.0, "leila");
}

#[test]
fn the_shown_name_is_changed_in_a_dialog() {
    let world = world();
    let mut app = page(&world, Lang::En);
    press(&mut app, Act::UserRename(1));
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::UserRename(1))
    );
    // The field starts with the current name.
    assert!(shows(&mut app, "leila display"));
    // An empty name is not sent.
    retype(&mut app, "  ");
    press(&mut app, Act::DialogOk);
    assert!(log(&world).is_empty());
    assert!(app.state.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    retype(&mut app, "ليلى");
    press(&mut app, Act::DialogOk);
    assert_eq!(last_call(&world), "account.user_rename leila ليلى");
    assert!(app.state.dialog.is_none());
    assert!(shows(&mut app, "ليلى"));
    // A refusal stays in the dialog.
    world.borrow_mut().refuse = Some(Text::key("accountd.refused.invalid_display_name"));
    press(&mut app, Act::UserRename(0));
    retype(&mut app, "x");
    press(&mut app, Act::DialogOk);
    let error = app.state.dialog.as_ref().and_then(|d| d.error.clone());
    assert_eq!(
        error.map(|e| e.key),
        Some("accountd.refused.invalid_display_name".into())
    );
}

/// A PNG of `w`×`h` pixels with a colour gradient.
fn png_of(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("header");
    let data: Vec<u8> = (0..w * h)
        .flat_map(|i| [(i % 251) as u8, (i / 7 % 253) as u8, (i % 13 * 19) as u8])
        .collect();
    writer.write_image_data(&data).expect("data");
    drop(writer);
    out
}

fn picked(world: &Shared, uri: &str, bytes: Vec<u8>) {
    let mut w = world.borrow_mut();
    let ticket = w.system.picker.asked.last().expect("asked").1.clone();
    w.system.picker.files.push((uri.into(), bytes));
    w.system.picker.answers.push(Picked {
        ticket,
        choice: Some(Choice {
            uri: uri.into(),
            path: format!("/data/ultar/areas/{}", uri.trim_start_matches("files://")),
            name: "x".into(),
        }),
        replace: false,
    });
}

#[test]
fn a_picture_is_chosen_in_files_checked_and_made_small() {
    let world = world();
    let mut app = page(&world, Lang::En);
    press(&mut app, Act::UserPicture(1));
    let asked = world.borrow().system.picker.asked.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, Purpose::File);
    // A large photo: sent small, as a PNG the account service takes.
    picked(
        &world,
        "files://media-pictures/leila.png",
        png_of(1200, 800),
    );
    app.poll().expect("poll");
    assert_eq!(last_call(&world), "account.user_picture leila");
    let sent = world
        .borrow()
        .system
        .accounts
        .pictures
        .last()
        .cloned()
        .expect("sent");
    assert!(sent.1.starts_with(b"\x89PNG") && sent.1.len() <= MAX_PICTURE_BYTES);
    let decoder = png::Decoder::new(sent.1.as_slice());
    let info = decoder.read_info().expect("png").info().clone();
    assert_eq!((info.width, info.height), (192, 192), "square and small");
    // Not a picture: nothing is sent, the reason stands at the row.
    let calls = log(&world).len();
    press(&mut app, Act::UserPicture(1));
    picked(&world, "files://documents/notes.txt", b"hello".to_vec());
    app.poll().expect("poll");
    assert_eq!(log(&world).len(), calls, "nothing sent");
    let error = app.state.more.user_error.clone().expect("error");
    assert_eq!(error.0, "leila");
    assert_eq!(error.1.key, "app.settings.users.picture.unsupported");
    assert!(shows(&mut app, "Choose a PNG or JPEG picture."));
    // Cancelled in Files: nothing happens.
    press(&mut app, Act::UserPicture(1));
    let ticket = world
        .borrow()
        .system
        .picker
        .asked
        .last()
        .expect("asked")
        .1
        .clone();
    world.borrow_mut().system.picker.answers.push(Picked {
        ticket,
        choice: None,
        replace: false,
    });
    app.poll().expect("poll");
    assert_eq!(log(&world).len(), calls);
}

#[test]
fn removing_keeps_the_files_unless_deleting_is_confirmed_again() {
    let world = world();
    world
        .borrow_mut()
        .system
        .users
        .as_mut()
        .expect("users")
        .push(user("omar", 1002, UserKind::Standard, false));
    let mut app = page(&world, Lang::En);
    // The signed-in user cannot be removed.
    assert!(disabled(&mut app, Act::UserRemove(0)));
    // Keep: the safe default of the question.
    press(&mut app, Act::UserRemove(1));
    press(&mut app, Act::DialogOk);
    assert_eq!(last_call(&world), "account.user_remove leila keep");
    // Delete: a second question; cancelling it sends nothing.
    press(&mut app, Act::UserRemove(1));
    press(&mut app, Act::DialogAlt);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::UserDelete(1))
    );
    assert!(shows(&mut app, "cannot be undone"));
    press(&mut app, Act::DialogCancel);
    assert!(app.state.dialog.is_none());
    assert_eq!(last_call(&world), "account.user_remove leila keep");
    press(&mut app, Act::UserRemove(1));
    press(&mut app, Act::DialogAlt);
    press(&mut app, Act::DialogOk);
    assert_eq!(last_call(&world), "account.user_remove omar delete");
    assert_eq!(app.state.more.users.len(), 1);
}

#[test]
fn a_user_that_cannot_sign_in_is_marked_and_can_only_be_removed() {
    let world = world();
    {
        let mut w = world.borrow_mut();
        let users = w.system.users.as_mut().expect("users");
        users[1].can_sign_in = false;
    }
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let mut app = page(&world, lang);
        let tr = app.ui.translator().clone();
        let note = tr.try_t("app.settings.users.cannot_sign_in").expect("text");
        assert!(shows(&mut app, &note), "{lang:?}");
    }
    let mut app = page(&world, Lang::En);
    for act in [
        Act::UserAdmin(1),
        Act::UserRename(1),
        Act::UserPicture(1),
        Act::UserPassword(1),
    ] {
        assert!(app.view.node(act).is_none(), "{act:?}");
    }
    assert!(!disabled(&mut app, Act::UserRemove(1)));
    press(&mut app, Act::UserRemove(1));
    press(&mut app, Act::DialogOk);
    assert_eq!(last_call(&world), "account.user_remove leila keep");
}

#[test]
fn automatic_sign_in_is_one_switch_per_user_and_needs_the_encrypted_disk() {
    let world = world();
    world.borrow_mut().system.accounts.auto_login_possible = true;
    let mut app = page(&world, Lang::En);
    assert!(!disabled(&mut app, Act::UserAutoLogin(1)));
    press(&mut app, Act::UserAutoLogin(1));
    assert_eq!(last_call(&world), "account.user_auto_login leila");
    press(&mut app, Act::UserAutoLogin(0));
    assert_eq!(last_call(&world), "account.user_auto_login anas");
    let flags: Vec<bool> = app.state.more.users.iter().map(|u| u.auto_login).collect();
    assert_eq!(flags, vec![true, false], "one user at a time");
    press(&mut app, Act::UserAutoLogin(0));
    assert_eq!(last_call(&world), "account.user_auto_login -");
    // The system dialog was cancelled: the reason stands at the row.
    world.borrow_mut().refuse = Some(Text::key("accountd.refused.not_authorized"));
    press(&mut app, Act::UserAutoLogin(1));
    assert!(app.state.more.users.iter().all(|u| !u.auto_login));
    assert_eq!(
        app.state.more.user_error.as_ref().map(|e| e.0.as_str()),
        Some("leila")
    );
    // Without an encrypted, unlocked data partition the switch is off-limits and says why.
    world.borrow_mut().system.accounts.auto_login_possible = false;
    let mut app = page(&world, Lang::En);
    assert!(disabled(&mut app, Act::UserAutoLogin(1)));
    assert!(shows(&mut app, "encrypted"));
}
