//! What the pointer lies on stays under it when the services change the Wi-Fi page (N-167). The
//! networks a search finds come above the saved ones: "Forget" moved away from under the pointer,
//! and the click forgot another network or joined one.

use super::App;
use crate::action::Act;
use crate::areas::{PageKind, StatusKind};
use crate::state::{State, SubPage};
use crate::view::GAP;
use std::time::Instant;
use ultar_ui::event::Action;
use ultar_ui::geom::Rect;
use ultar_ui::ui::NodeId;

/// A control of the page: what it does and to which network – not in which row.
#[derive(Debug, Clone, PartialEq)]
struct Control {
    act: Act,
    ssid: String,
    node: NodeId,
    rect: Rect,
}

/// Where the controls of the page stood.
#[derive(Debug, Clone, Default)]
pub(super) struct Places {
    controls: Vec<Control>,
    /// What had the focus.
    focus: Option<(Act, String)>,
    /// Empty space the window shows below the page's end.
    room: f32,
}

/// What a control does and to which network, for the page `state` shows.
fn name_of(act: Act, state: &State) -> Option<(Act, String)> {
    let wifi = &state.status.wifi;
    let known = |i: usize| wifi.known.get(i).cloned();
    Some(match act {
        Act::WifiJoin(i) => (Act::WifiJoin(0), wifi.others().get(i)?.ssid.clone()),
        Act::WifiForget(i) => (Act::WifiForget(0), known(i)?),
        Act::WifiAuto(i) => (Act::WifiAuto(0), known(i)?),
        act => (act, String::new()),
    })
}

impl Places {
    pub(super) fn room(&self) -> f32 {
        self.room
    }

    fn of(&self, act: Act, ssid: &str) -> Option<&Control> {
        let mut all = self.controls.iter();
        all.find(|c| c.act == act && c.ssid == ssid)
    }

    /// How far the control nearest to the height `y`, of those that are still there, went down.
    fn moved(&self, now: &Places, y: f32) -> Option<f32> {
        let far = |r: &Rect| (r.y - y).max(y - r.bottom()).max(0.0);
        let still = |c: &Control| Some((far(&c.rect), now.of(c.act, &c.ssid)?.rect.y - c.rect.y));
        let still = self.controls.iter().filter_map(still);
        still.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, by)| by)
    }
}

impl App {
    /// The controls of the Wi-Fi page as they stand now (`None`: another page, or a dialog over it).
    pub(super) fn places(&mut self) -> Option<Places> {
        let wifi = self.state.page() == PageKind::Status(StatusKind::Wifi);
        let page = wifi && self.state.sub == SubPage::None && !self.state.results;
        if !page || self.state.compact_list || self.state.dialog.is_some() {
            return None;
        }
        self.ui.layout();
        let control = |&(node, act): &(NodeId, Act)| {
            let ((act, ssid), rect) = (name_of(act, &self.state)?, self.ui.rect(node)?);
            Some(Control {
                act,
                ssid,
                node,
                rect,
            })
        };
        let focus = self.ui.focused().and_then(|n| self.view.page.act(n));
        let pane = self.ui.rect(self.view.main?)?;
        let below = self.view.below.and_then(|node| self.ui.rect(node));
        let below = below.map_or(0.0, |r| r.h + GAP.points());
        let end = self.ui.rect(self.view.content?)?.bottom() - below;
        let entries = self.view.page.entries().iter();
        Some(Places {
            controls: entries.filter_map(control).collect(),
            focus: focus.and_then(|act| name_of(act, &self.state)),
            room: (pane.bottom() - end).max(0.0),
        })
    }

    /// The services changed the page, its controls stood at `before`: the one under the pointer
    /// (or the nearest) stands there again, and the focus is where it was.
    pub(super) fn keep_places(&mut self, before: Places, now: Instant) {
        let Some(after) = self.places() else {
            return;
        };
        if after.controls == before.controls {
            return;
        }
        if let Some((act, ssid)) = &before.focus {
            // (a network that is gone: not the one that stands in its row now)
            let node = after.of(*act, ssid).map(|c| c.node);
            let node = node.or_else(|| self.view.node(Act::WifiRescan));
            if let Some(node) = node.filter(|n| self.ui.focused() != Some(*n)) {
                let _ = self.ui.focus(node);
            }
        }
        let main = self.view.main;
        let over = main.and_then(|m| Some((m, self.ui.rect(m)?, self.ui.pointer()?)));
        if let Some((main, _, at)) = over.filter(|(_, pane, at)| pane.contains(*at)) {
            let by = before.moved(&after, at.y).unwrap_or_default();
            let offset = self.ui.scroll_offset(main).unwrap_or_default();
            let _ = self.ui.set_scroll_offset(main, offset + by);
        }
        self.turns.stood = Some((now, before));
    }

    /// Whether the click `action` was made for the control it hit: right after the services changed
    /// the page only one that stood there before counts.
    pub(super) fn meant(&self, action: &Action, now: Instant) -> bool {
        let settle = self.state.status.lines.forget.settle();
        let Some((_, stood)) = (self.turns.stood.as_ref())
            .filter(|(at, _)| now.saturating_duration_since(*at) < settle)
        else {
            return true;
        };
        // a key is for what has the focus, wherever that stands
        let act = self.view.page.act(action.node);
        let named = act.and_then(|act| name_of(act, &self.state));
        let (None, Some((act, ssid)), Some(is)) =
            (self.ui.last_key(), named, self.ui.rect(action.node))
        else {
            return true;
        };
        let was = stood.of(act, &ssid).map(|c| c.rect);
        was.is_some_and(|was| (is.y - was.y).abs() < was.h / 2.0)
    }
}
