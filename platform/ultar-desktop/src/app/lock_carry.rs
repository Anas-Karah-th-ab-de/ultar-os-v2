//! What is typed at the sign-in, and what the lock screen keeps of it when its tree is built
//! again.

use super::lock::LockApp;
use crate::lock::LockState;
use crate::view::{Target, View};
use ultar_bus::messages::auth::Secret;

impl LockApp {
    /// Empties the password field (its buffer is wiped).
    pub(super) fn wipe_secret(&mut self) {
        let view = self.surface.and_then(|id| self.host.view_mut(id));
        if let Some(view) = view {
            if let Some(field) = view.node(&Target::Password) {
                let _ = view.ui.set_text(field, "");
            }
        }
    }

    /// The name is typed: the password is next.
    pub(super) fn focus_secret(&mut self) {
        let view = self.surface.and_then(|id| self.host.view_mut(id));
        if let Some(view) = view {
            if let Some(field) = view.node(&Target::Password) {
                let _ = view.ui.focus(field);
            }
        }
    }
}

/// Takes who signs in from the field for the name (`LockState::asks_name`); `false`: nothing
/// is typed there yet, and it is what comes next.
pub(super) fn read_name(view: &mut View, state: &mut LockState) -> bool {
    let Some(field) = view.node(&Target::AccountName) else {
        return false;
    };
    let typed = view.ui.text(field).unwrap_or_default().trim().to_owned();
    if typed.is_empty() {
        let _ = view.ui.focus(field);
        return false;
    }
    state.name_typed(&typed);
    true
}

/// A rebuilt sign-in keeps what was typed (found on the Ultar kernel under KVM: every rebuild –
/// a late settings answer, a layout or media notice – emptied the password field between two
/// keys): the text moves from the old field (emptied, its buffer wiped) into the new one. A
/// tree without the field (cover, hidden) gets nothing; the old text is wiped all the same. The
/// name typed above it moves too, and the caret stays in the field where it was.
pub(super) fn carry(old: &mut View, new: &mut View) {
    let Some(from) = old.node(&Target::Password) else {
        return;
    };
    let secret = Secret::new(old.ui.text(from).unwrap_or_default().to_owned());
    let _ = old.ui.set_text(from, "");
    let to = new.node(&Target::Password);
    if let Some(to) = to {
        let _ = new.ui.set_text(to, secret.expose());
    }
    let names = old
        .node(&Target::AccountName)
        .zip(new.node(&Target::AccountName));
    if let Some((from, name)) = names {
        let typed = old.ui.text(from).unwrap_or_default().to_owned();
        let _ = new.ui.set_text(name, &typed);
        let there = old.ui.focused() == Some(from) || typed.is_empty();
        if let Some(next) = if there { Some(name) } else { to } {
            let _ = new.ui.focus(next);
        }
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

    fn state() -> LockState {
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
        s.show_sign_in();
        s
    }

    fn tree(sign_in: bool) -> View {
        let mut s = state();
        if !sign_in {
            s.back();
        }
        built(&s)
    }

    fn built(s: &LockState) -> View {
        let look = Look::new(Lang::En, ThemeKind::Dark);
        let tr = crate::i18n::translator_or_keys(Lang::En);
        let time = LocalTime::at(0, 0);
        view::build(s, (0, time), look, Size::new(1280.0, 800.0), &tr)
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
        carry(&mut old, &mut new);
        assert_eq!(typed(&new), "24680");
        assert_eq!(typed(&old), "");
    }

    #[test]
    fn the_cover_gets_nothing_and_the_old_field_is_wiped() {
        let (mut old, mut cover) = (tree(true), tree(false));
        let field = old.node(&Target::Password).unwrap();
        old.ui.set_text(field, "24680").unwrap();
        assert!(cover.node(&Target::Password).is_none());
        carry(&mut old, &mut cover);
        assert_eq!(typed(&old), "");
    }

    /// The accounts are not listed: the name comes first, and it and the caret stay.
    #[test]
    fn a_typed_name_stays_and_so_does_the_caret() {
        let mut s = state();
        s.users = vec![s.user.clone().unwrap(); 2];
        s.prefs.list_on_login = false;
        let mut old = built(&s);
        let of = |v: &View| [&Target::AccountName, &Target::Password].map(|t| v.node(t).unwrap());
        let [name, _] = of(&old);
        assert_eq!(old.ui.focused(), Some(name));
        assert!(!read_name(&mut old, &mut s), "nothing typed yet");
        old.ui.set_text(name, " Leila ").unwrap();
        for at in [0, 1] {
            let field = of(&old)[at];
            old.ui.focus(field).unwrap();
            let mut new = built(&s);
            carry(&mut old, &mut new);
            assert_eq!(new.ui.focused(), Some(of(&new)[at]));
            old = new;
        }
        assert!(read_name(&mut old, &mut s));
        assert_eq!(s.user.unwrap().name, "leila");
    }
}
