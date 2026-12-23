//! Clicks on the account page: signed in, signed out, the portal and the paid functions
//! (moved out of `clicks.rs`).

mod common;

use common::*;
use ultar_bus::messages::account_service::AccountService;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::state::DialogPurpose;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

/// Every toast closed, as after its time ran out: the "copied" toast floats over the bottom of
/// the page and closes by itself after motion.toast; the tests do not wait the four seconds
/// (with Ultar Klar's type sizes the account buttons sit under it).
fn toasts_closed(app: &mut ultar_settings::App) {
    for id in app.ui.toasts() {
        app.ui.hide_toast(id);
    }
}

#[test]
fn account_signed_in_clicks() {
    let (world, mut app) = wide("accounts", true);
    let copy = node(&app, Act::AccountCopy);
    click(&mut app, copy);
    let copied = world.borrow().out.clipboard.clone();
    assert_eq!(copied.as_deref(), Some("UOS-XXXX-XXXX"));
    let qr = node(&app, Act::AccountQr);
    click(&mut app, qr);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::Qr)
    );
    key(&mut app, Key::Escape);
    assert!(app.state.dialog.is_none(), "Esc closes");
    for s in AccountService::ALL {
        let n = node(&app, Act::AccountServiceSwitch(s));
        click(&mut app, n);
        assert!(last(&world).starts_with(&format!("account.set_service {s:?}")));
    }
    toasts_closed(&mut app); // the "copied" toast would cover the account buttons
    let change = node(&app, Act::AccountChangePassword);
    click(&mut app, change);
    let fields = app.view.dialog_fields.clone();
    for (f, t) in fields
        .iter()
        .zip(["old-pass-1", "new-pass-123", "other-pass-9"])
    {
        click(&mut app, *f);
        type_text(&mut app, t);
    }
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert!(
        app.state.dialog.as_ref().is_some_and(|d| d.error.is_some()),
        "passwords differ"
    );
    let cancel = node(&app, Act::DialogCancel);
    click(&mut app, cancel);
    assert!(app.state.dialog.is_none());
    let dev_out = node(&app, Act::AccountDeviceSignOut(1));
    click(&mut app, dev_out);
    assert_eq!(last(&world), "account.device_sign_out 2");
    let remove = node(&app, Act::AccountDeviceRemove(2));
    click(&mut app, remove);
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert_eq!(last(&world), "account.device_remove 3");
    let delete = node(&app, Act::AccountDelete);
    click(&mut app, delete);
    let f = app.view.dialog_fields[0];
    click(&mut app, f);
    type_text(&mut app, "secret-pass");
    let ok = node(&app, Act::DialogOk);
    click(&mut app, ok);
    assert_eq!(last(&world), "account.delete");
    assert!(
        app.view.node(Act::AccountPortal).is_some(),
        "signed out after delete"
    );
}

#[test]
fn account_signed_out_clicks() {
    let (world, mut app) = wide("accounts", false);
    // an older account is optional: name without password is refused before anything is asked
    let user = node(&app, Act::AccountUser);
    click(&mut app, user);
    type_text(&mut app, "anas");
    let portal = node(&app, Act::AccountPortal);
    click(&mut app, portal);
    assert_ne!(last(&world), "account.portal_start anas");
    let pw = node(&app, Act::AccountPassword);
    click(&mut app, pw);
    type_text(&mut app, "Str0ng-Passw0rd");
    let show = node(&app, Act::AccountShow);
    click(&mut app, show);
    let revealed = matches!(
        app.ui.widget(pw),
        Some(ultar_ui::widgets::Widget::TextField(f)) if f.is_revealed()
    );
    assert!(
        revealed,
        "account.show: the button beside the field shows the password"
    );
    let server = node(&app, Act::AccountServer);
    assert!(
        !app.ui.is_disabled(server),
        "server editable while signed out"
    );
    let portal = node(&app, Act::AccountPortal);
    click(&mut app, portal);
    assert_eq!(last(&world), "account.portal_start anas");
    // waiting: the code with its QR code and a cancel button, no form
    assert!(
        app.view.node(Act::AccountUser).is_none(),
        "no form while waiting"
    );
    let cancel = node(&app, Act::AccountPortalCancel);
    click(&mut app, cancel);
    assert_eq!(last(&world), "account.portal_cancel");
    assert!(
        app.view.node(Act::AccountPortal).is_some(),
        "back to the form"
    );
}

#[test]
fn account_portal_without_older_account() {
    let (world, mut app) = wide("accounts", false);
    let portal = node(&app, Act::AccountPortal);
    click(&mut app, portal);
    assert_eq!(last(&world), "account.portal_start ");
    assert!(app.view.node(Act::AccountPortalCancel).is_some());
}

#[test]
fn account_paid_functions_say_until_when_or_that_they_are_not_bought() {
    use ultar_bus::messages::account_service::PaidFeature;
    let world = board_world(3, true);
    if let Some(a) = world.borrow_mut().account.as_mut() {
        a.features = vec![
            PaidFeature {
                feature: "vpn".into(),
                until: 4_102_444_800, // 01.01.2100
            },
            PaidFeature {
                feature: "helper".into(),
                until: 1_000,
            },
        ];
    }
    let app = app(
        &world,
        Lang::De,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "accounts",
    );
    // the sublabels of the rows (walk the whole tree)
    let mut texts = Vec::new();
    let mut stack = vec![app.ui.root()];
    while let Some(id) = stack.pop() {
        if let Some(ultar_ui::widgets::Widget::Row(r)) = app.ui.widget(id) {
            if let Some(sub) = &r.sublabel {
                texts.push(sub.resolve(app.ui.translator()).into_owned());
            }
        }
        stack.extend_from_slice(app.ui.children(id));
    }
    let all: String = texts
        .join("\n")
        .chars()
        .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}'))
        .collect();
    assert!(all.contains("aktiv bis 01.01.2100"), "{all}");
    assert!(all.contains("Abgelaufen am 01.01.1970"), "{all}");
    assert!(all.contains("Nicht gekauft"), "calls not bought: {all}");
}

/// `account.signout`: the button of the signed-in page signs the device out through the
/// account service, and the page shows the sign-in form again.
#[test]
fn account_sign_out_signs_out_and_shows_the_form() {
    let (world, mut app) = wide("accounts", true);
    assert!(app.view.node(Act::AccountPortal).is_none(), "signed in");
    let out = node(&app, Act::AccountSignOut);
    click(&mut app, out);
    assert_eq!(last(&world), "account.sign_out");
    assert!(
        app.view.node(Act::AccountPortal).is_some(),
        "the sign-in form is shown again"
    );
    assert!(app.view.node(Act::AccountSignOut).is_none());
}
