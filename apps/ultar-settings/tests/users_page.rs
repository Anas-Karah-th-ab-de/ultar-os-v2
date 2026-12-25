//! Finding N11, the Users page: it shows the users the account service lists (the installer's
//! administrator among them, signed in), and its buttons reach the same service – a new
//! password and removing another user. "No users yet" appears only for a really empty list,
//! never when the service could not be read.

mod common;

use common::*;
use ultar_bus::messages::account_local::{PictureInfo, UserKind};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::LocalUser;
use ultar_settings::App;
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

fn world(users: Option<Vec<LocalUser>>) -> Shared {
    let world = board_world(1, true);
    world.borrow_mut().system.users = users;
    world
}

fn page(world: &Shared) -> App {
    let size = content_size(1440.0, 900.0);
    app(world, Lang::En, ThemeKind::Dark, size, "users")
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
    let tree = app.ui.a11y_tree();
    tree.iter().any(|n| n.id == id && n.state.disabled)
}

fn fill_and_confirm(app: &mut App, values: &[&str]) {
    for (field, text) in values.iter().enumerate() {
        let node = app.view.node(Act::DialogField(field)).expect("field");
        click(app, node);
        type_text(app, text);
    }
    let ok = app.view.node(Act::DialogOk).expect("ok");
    click(app, ok);
}

#[test]
fn the_installers_user_is_listed_and_managed_through_the_account_service() {
    let installer = user("anas", 1000, UserKind::Administrator, true);
    let leila = user("leila", 1001, UserKind::Standard, false);
    let world = world(Some(vec![installer, leila]));
    let mut app = page(&world);
    assert!(!shows(&mut app, "No users yet"), "{:?}", texts(&mut app));
    assert!(shows(&mut app, "anas display") && shows(&mut app, "Administrator"));
    assert!(shows(&mut app, "leila display") && shows(&mut app, "Standard user"));
    // The signed-in user cannot be removed; the other one can.
    assert!(disabled(&mut app, Act::UserRemove(0)));
    assert!(!disabled(&mut app, Act::UserRemove(1)));
    // A new password for the installer's user goes to the account service.
    let password = app.view.node(Act::UserPassword(0)).expect("password");
    click(&mut app, password);
    // a password guessed quickly is refused in the dialog, nothing is sent (OFFEN-PLAN 11.23 (c))
    let before = log(&world).len();
    fill_and_confirm(&mut app, &["password1", "password1"]);
    assert_eq!(log(&world).len(), before, "{:?}", log(&world));
    assert!(app.state.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    assert!(
        shows(&mut app, "too easy to guess"),
        "{:?}",
        texts(&mut app)
    );
    for field in 0..2 {
        let node = app.view.node(Act::DialogField(field)).expect("field");
        app.ui.set_text(node, "").unwrap();
    }
    fill_and_confirm(&mut app, &["Zeder-Mond-48!", "Zeder-Mond-48!"]);
    assert_eq!(
        log(&world).last().expect("call"),
        "account.user_password anas"
    );
    assert!(app.state.dialog.is_none());
    // Removing the other user: asked first, then the service is told, the row goes.
    let remove = app.view.node(Act::UserRemove(1)).expect("remove");
    click(&mut app, remove);
    let ok = app.view.node(Act::DialogOk).expect("ok");
    click(&mut app, ok);
    assert_eq!(
        log(&world).last().expect("call"),
        "account.user_remove leila keep"
    );
    assert!(!shows(&mut app, "leila display"));
    assert_eq!(app.state.more.users.len(), 1);
}

#[test]
fn no_users_is_said_only_when_the_service_says_so() {
    let world = world(Some(Vec::new()));
    let mut app = page(&world);
    assert!(shows(&mut app, "No users yet"));
    // The account service does not answer: the page says so instead of "no users".
    let world = self::world(None);
    let mut app = page(&world);
    assert!(!shows(&mut app, "No users yet"), "{:?}", texts(&mut app));
    assert!(app.state.more.users_error.is_some());
}

/// Found at the device (G1, 24.12.2026): the page kept what the first answer said about a user
/// just added until it was opened again. It follows what the account service tells
/// (`account.users`) while it is open; an open dialog keeps the list it was opened from.
#[test]
fn the_list_follows_the_account_service_while_the_page_is_open() {
    let mut new = user("leila", 1001, UserKind::Standard, false);
    new.can_sign_in = false;
    let anas = user("anas", 1000, UserKind::Administrator, true);
    let world = world(Some(vec![anas.clone(), new.clone()]));
    let mut app = page(&world);
    let cannot = "Cannot sign in";
    assert!(shows(&mut app, cannot));
    new.can_sign_in = true;
    let told = vec![anas.clone(), new.clone()];
    world.borrow_mut().system.accounts.told = Some(told);
    app.poll().unwrap();
    assert!(!shows(&mut app, cannot));
    // a dialog about user 1 is open: the list does not move under it, only afterwards
    let act = Act::UserRemove(1);
    let n = node(&app, act);
    click(&mut app, n);
    world.borrow_mut().system.accounts.told = Some(vec![anas]);
    app.poll().unwrap();
    assert_eq!(app.state.more.users.len(), 2);
    let cancel = node(&app, Act::DialogCancel);
    click(&mut app, cancel);
    app.poll().unwrap();
    assert_eq!(app.state.more.users.len(), 1);
    assert!(app.view.node(act).is_none());
}
