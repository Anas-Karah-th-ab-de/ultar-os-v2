//! What the lock screen keeps when its tree is built again.

use crate::view::{Target, View};
use ultar_bus::messages::auth::Secret;

/// A rebuilt sign-in keeps what was typed (found on the Ultar kernel under KVM: every rebuild –
/// a late settings answer, a layout or media notice – emptied the password field between two
/// keys): the text moves from the old field (emptied, its buffer wiped) into the new one. A
/// tree without the field (cover, hidden) gets nothing; the old text is wiped all the same.
pub(super) fn carry_secret(old: &mut crate::view::View, new: &mut crate::view::View) {
    let Some(from) = old.node(&Target::Password) else {
        return;
    };
    let secret = Secret::new(old.ui.text(from).unwrap_or_default().to_owned());
    let _ = old.ui.set_text(from, "");
    if let Some(to) = new.node(&Target::Password) {
        let _ = new.ui.set_text(to, secret.expose());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::{view, LockState};
    use crate::model::time::LocalTime;
    use crate::view::Look;
    use ultar_bus::messages::auth::UserInfo;
    use ultar_i18n::Lang;
    use ultar_ui::geom::Size;
    use ultar_ui::tokens::ThemeKind;

    fn tree(sign_in: bool) -> View {
        let mut s = LockState {
            user: Some(UserInfo {
                name: "anas".into(),
                display_name: "Anas".into(),
                has_pin: false,
                admin: true,
            }),
            ..LockState::default()
        };
        s.locked();
        if sign_in {
            s.show_sign_in();
        }
        let look = Look::new(Lang::En, ThemeKind::Dark);
        let tr = crate::i18n::translator_or_keys(Lang::En);
        let time = LocalTime::at(0, 0);
        view::build(&s, (0, time), look, Size::new(1280.0, 800.0), &tr)
            .unwrap()
            .unwrap()
    }

    fn typed(v: &View) -> String {
        let field = v.node(&Target::Password).unwrap();
        v.ui.text(field).unwrap_or_default().to_owned()
    }

    #[test]
    fn a_rebuilt_sign_in_keeps_the_typed_password_and_the_old_field_is_empty() {
        let (mut old, mut new) = (tree(true), tree(true));
        let field = old.node(&Target::Password).unwrap();
        old.ui.set_text(field, "24680").unwrap();
        carry_secret(&mut old, &mut new);
        assert_eq!(typed(&new), "24680");
        assert_eq!(typed(&old), "");
    }

    #[test]
    fn the_cover_gets_nothing_and_the_old_field_is_wiped() {
        let (mut old, mut cover) = (tree(true), tree(false));
        let field = old.node(&Target::Password).unwrap();
        old.ui.set_text(field, "24680").unwrap();
        assert!(cover.node(&Target::Password).is_none());
        carry_secret(&mut old, &mut cover);
        assert_eq!(typed(&old), "");
    }
}
