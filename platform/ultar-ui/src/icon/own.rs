//! Pictures apps bring themselves (programs from other systems). The shell reads them as raw,
//! bounded pixels and keeps them here; [`IconId::Own`] then stands for one wherever an app is
//! drawn. A picture somebody else chose must not pass for a system app: its symbol carries the
//! sign of the system it comes from in the corner (`widgets/app_symbol.rs`).

use super::IconId;
use crate::widgets::Preview;
use std::cell::RefCell;

/// Most pictures kept (per thread; an app that comes later shows the sign of its origin).
pub const MAX_OWN: usize = 256;

/// The picture of an app and the sign of the system it comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnPicture {
    app: String,
    pub(crate) picture: Preview,
    pub(crate) origin: IconId,
}

thread_local! {
    static OWN: RefCell<Vec<OwnPicture>> = const { RefCell::new(Vec::new()) };
}

/// Keeps the picture of `app` (in place of one kept before) and gives the icon that stands
/// for it.
pub fn keep(app: &str, picture: Preview, origin: IconId) -> IconId {
    let own = OwnPicture {
        app: app.to_owned(),
        picture,
        origin,
    };
    OWN.with_borrow_mut(|all| {
        let at = all.iter().position(|o| o.app == app);
        match at {
            Some(i) => all[i] = own,
            None if all.len() < MAX_OWN => all.push(own),
            None => return origin,
        }
        let at = at.unwrap_or(all.len() - 1);
        u16::try_from(at).map_or(origin, IconId::Own)
    })
}

/// What `icon` shows when it is a picture kept here.
pub(crate) fn of(icon: IconId) -> Option<OwnPicture> {
    let IconId::Own(n) = icon else {
        return None;
    };
    OWN.with_borrow(|all| all.get(usize::from(n)).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_place_and_the_number_is_bounded() {
        let picture = |v: u8| Preview::new(1, 1, vec![v; 4]).unwrap();
        let a = keep("a", picture(1), IconId::Windows);
        let b = keep("b", picture(2), IconId::Package);
        assert_ne!(a, b);
        assert_eq!(keep("a", picture(3), IconId::Windows), a, "in its place");
        assert_eq!(of(a).unwrap().picture.rgba(), [3; 4]);
        assert_eq!(of(b).unwrap().origin, IconId::Package);
        assert!(of(IconId::Gear).is_none() && of(IconId::Own(999)).is_none());
        for i in 0..MAX_OWN {
            keep(&format!("x{i}"), picture(9), IconId::Android);
        }
        assert_eq!(keep("late", picture(9), IconId::Android), IconId::Android);
        assert_eq!(keep("b", picture(4), IconId::Package), b);
    }
}
