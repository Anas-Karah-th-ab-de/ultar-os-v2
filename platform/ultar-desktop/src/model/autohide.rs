//! The bar hides itself (`bar.autohide`): when the setting is on, the pointer has left the
//! bar and nothing of the bar is open, it is hidden after [`HIDE_AFTER_MS`]; the pointer at
//! its screen edge shows it at once. Off (the standard): the bar is always shown.
//!
//! Only what is decided lives here; the compositor does the hiding
//! (`Request::SetPanelHidden`: nothing reserved, only the edge line takes the pointer).

use super::{Desktop, Open};

/// How long after the pointer left the bar it is hidden (ms).
pub const HIDE_AFTER_MS: u64 = 400;

/// Whether the bar is hidden and since when nothing keeps it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AutoHide {
    /// The compositor was told to hide the bar.
    hidden: bool,
    /// Since when (ms) nothing keeps the bar shown.
    free_since: Option<u64>,
}

impl AutoHide {
    /// The bar is hidden.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Looks at the bar at `now` (ms of a steady clock). `on`: the setting; `kept`: the
    /// pointer is on the bar or something of it is open ([`keeps_bar`]). `Some(hidden)` when
    /// the compositor must be told to hide or show it.
    pub fn step(&mut self, on: bool, kept: bool, now: u64) -> Option<bool> {
        if !on || kept {
            self.free_since = None;
            return std::mem::take(&mut self.hidden).then_some(false);
        }
        let since = *self.free_since.get_or_insert(now);
        if !self.hidden && now.saturating_sub(since) >= HIDE_AFTER_MS {
            self.hidden = true;
            return Some(true);
        }
        None
    }

    /// Milliseconds until the bar is due to hide (`None`: it is hidden, kept or not asked to).
    pub fn wait(&self, now: u64) -> Option<u64> {
        let since = self.free_since.filter(|_| !self.hidden)?;
        Some((since + HIDE_AFTER_MS).saturating_sub(now))
    }

    /// The bar's surface is a new one (the shape changed): it is shown.
    pub fn reset(&mut self) {
        *self = AutoHide::default();
    }
}

/// What of the desktop's state keeps the bar shown at `now` (wall clock, ms): an open
/// sheet, menu or overview, a banner, a mesh toast, the pill while another device sees this
/// screen (all popups of the bar – the compositor hides them with it), or an app tile being
/// dragged out of the grid.
pub fn keeps_bar(d: &Desktop, now: u64) -> bool {
    d.open != Open::None
        || d.svc.signs.view.watched_by.is_some()
        || d.places.dragging.is_some()
        || !d.svc.mesh.toasts.is_empty()
        || !d.banners(now).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn off_is_always_shown() {
        let mut a = AutoHide::default();
        for now in [0, 400, 10_000] {
            assert_eq!(a.step(false, false, now), None);
        }
        assert!(!a.hidden() && a.wait(10_000).is_none());
    }

    #[test]
    fn hidden_after_the_delay_and_shown_at_once() {
        let mut a = AutoHide::default();
        assert_eq!(a.step(true, true, 0), None, "the pointer is on the bar");
        assert_eq!(a.wait(0), None);
        // the pointer leaves at 1000
        assert_eq!(a.step(true, false, 1000), None);
        assert_eq!(a.wait(1100), Some(300));
        assert_eq!(a.step(true, false, 1399), None);
        // back within the delay: the time starts again
        assert_eq!(a.step(true, true, 1399), None);
        assert_eq!(a.step(true, false, 1500), None);
        assert_eq!(a.step(true, false, 1899), None);
        assert_eq!(a.step(true, false, 1900), Some(true));
        assert!(a.hidden());
        assert_eq!((a.step(true, false, 5000), a.wait(5000)), (None, None));
        // the pointer at the edge: shown at once, told once
        assert_eq!(a.step(true, true, 5001), Some(false));
        assert_eq!(a.step(true, true, 5002), None);
        assert!(!a.hidden());
    }

    #[test]
    fn switching_the_setting_off_shows_the_bar() {
        let mut a = AutoHide::default();
        a.step(true, false, 0);
        assert_eq!(a.step(true, false, 400), Some(true));
        assert_eq!(a.step(false, false, 401), Some(false));
        assert_eq!(a.step(false, false, 9000), None);
        a.step(true, false, 9000);
        a.step(true, false, 9400);
        assert!(a.hidden());
        a.reset();
        assert!(!a.hidden());
    }

    #[test]
    fn an_open_sheet_a_banner_or_a_drag_keeps_the_bar() {
        let mut d = Desktop::new(Lang::En);
        assert!(!keeps_bar(&d, 0));
        d.open = Open::Calendar;
        assert!(keeps_bar(&d, 0));
        let mut a = AutoHide::default();
        for now in [0, 400, 5000] {
            assert_eq!(a.step(true, keeps_bar(&d, now), now), None);
        }
        d.open = Open::None;
        assert_eq!(a.step(true, keeps_bar(&d, 5000), 5000), None);
        assert_eq!(a.step(true, keeps_bar(&d, 5400), 5400), Some(true));
        // a banner arrives: the bar comes back with it and stays while it is shown
        d.notes.post_local("org.ultar.files", 6000);
        let id = d.notes.list()[0].id;
        assert!(d.notes.show_banner(id, 6000));
        assert_eq!(a.step(true, keeps_bar(&d, 6000), 6000), Some(false));
        d.notes.hide_banners();
        assert!(!keeps_bar(&d, 6000));
        d.places.dragging = Some("org.ultar.files".into());
        assert!(keeps_bar(&d, 6000));
    }
}
