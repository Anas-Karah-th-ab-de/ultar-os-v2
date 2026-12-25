//! What a surface of the phone's programs shows: the tree, and which of its nodes are which
//! controls. The programs build a surface's whole tree again for every change of the model (the
//! device card alone changes every few seconds); a finger that is down at that moment holds a node
//! of the old tree. By the meaning of the nodes the press carries over to the same control of the
//! new tree (`Host::replace`) – without it the tap did nothing.

use crate::click::Click;
use crate::dialog::{DialogBuilt, DialogClick};
use crate::view::Built;
use std::ops::{Deref, DerefMut};
use ultar_shell_host::Tree;
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Widget;

/// What a node is, in every tree of its surface.
#[derive(Debug, Clone, PartialEq)]
enum Control {
    Click(Click),
    Answer(DialogClick),
    /// A field, slider, group or area, by its name in [`Built`].
    Part(&'static str),
}

/// A tree and its controls.
pub struct Shown {
    ui: Ui,
    controls: Vec<(NodeId, Control)>,
}

impl Shown {
    /// A tree of the shell or the lock screen.
    pub fn new(ui: Ui, built: &Built) -> Shown {
        let parts = [
            ("brightness", built.brightness),
            ("volume", built.volume),
            ("search", built.search),
            ("targets", built.targets),
            ("tiers", built.tiers),
            ("ask", built.ask),
            ("grid", built.grid),
            ("password", built.password),
            ("wifi_password", built.wifi_password),
            ("folder_name", built.folder_name),
            ("dock", built.dock),
        ];
        let clicks = built.clicks.iter();
        let clicks = clicks.map(|(node, click)| (*node, Control::Click(click.clone())));
        let parts = parts.into_iter();
        let parts = parts.filter_map(|(name, node)| Some((node?, Control::Part(name))));
        Shown {
            ui,
            controls: clicks.chain(parts).collect(),
        }
    }

    /// A tree of the system dialogs (one question; another question is another surface).
    pub fn dialog(ui: Ui, built: &DialogBuilt) -> Shown {
        let clicks = built.clicks.iter();
        let clicks = clicks.map(|(node, click)| (*node, Control::Answer(*click)));
        let field = built.password.map(|node| (node, Control::Part("password")));
        Shown {
            ui,
            controls: clicks.chain(field).collect(),
        }
    }

    /// The nodes that are `control`, in the order they were built (an app can be a favourite and
    /// in the grid).
    fn nodes<'a>(&'a self, control: &'a Control) -> impl Iterator<Item = NodeId> + 'a {
        let all = self.controls.iter();
        all.filter(move |(_, c)| c == control)
            .map(|(node, _)| *node)
    }
}

impl Shown {
    /// The scroll containers, in the order they were built.
    fn scrollers(&self) -> Vec<NodeId> {
        let (mut found, mut left) = (Vec::new(), vec![self.ui.root()]);
        while let Some(node) = left.pop() {
            if matches!(self.ui.widget(node), Some(Widget::Scroll(_))) {
                found.push(node);
            }
            left.extend(self.ui.children(node).iter().rev());
        }
        found
    }

    /// Goes on where the person is in `old`, the tree of the same page before: each list shows
    /// the same part (`from_top`: it begins again), and the helper's field keeps the keyboard.
    pub fn go_on(&mut self, old: &Shown, from_top: bool) {
        if !from_top {
            for (was, now) in old.scrollers().into_iter().zip(self.scrollers()) {
                let offset = old.ui.scroll_offset(was).unwrap_or(0.0);
                let _ = self.ui.set_scroll_offset(now, offset);
            }
        }
        let ask = Control::Part("ask");
        let (was, now) = (old.nodes(&ask).next(), self.nodes(&ask).next());
        if let Some(field) = now.filter(|_| was.is_some() && old.ui.focused() == was) {
            let _ = self.ui.focus(field);
        }
    }
}

impl Deref for Shown {
    type Target = Ui;
    fn deref(&self) -> &Ui {
        &self.ui
    }
}

impl DerefMut for Shown {
    fn deref_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }
}

impl Tree for Shown {
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }
    /// The same control is the node with the same meaning, at the same place among several.
    fn same_node(&self, old: &Shown, id: NodeId) -> Option<NodeId> {
        let (_, control) = old.controls.iter().find(|(node, _)| *node == id)?;
        let place = old.nodes(control).position(|node| node == id)?;
        self.nodes(control).nth(place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mobile, Screen};
    use crate::view::{self, metrics, Part};
    use ultar_bus::messages::agent::AgentState;
    use ultar_ui::event::{ActionKind, Event, PointerButton};
    use ultar_ui::geom::{Point, Size};
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::{InputMode, ThemeKind};
    use ultar_ui::Lang;

    /// `part` of the screen of `model`, `height` points high.
    fn tree(model: &Mobile, part: Part, height: f32) -> (Shown, Built) {
        let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
        let size = Size::new(360.0, height);
        let tr = crate::i18n::translator_or_keys(Lang::En);
        let mut ui = Ui::new(env, InputMode::Touch, size, tr).unwrap();
        let built = view::build(&mut ui, model, part).unwrap();
        ui.layout();
        (Shown::new(ui, &built), built)
    }

    /// The status bar for a battery level, and where its status part is.
    fn bar(battery: u8) -> (Shown, NodeId, Point) {
        let mut model = Mobile::default();
        model.unlocked();
        model.status.battery = Some(battery);
        let (shown, built) = tree(&model, Part::Status, metrics::status());
        let node = built.node(&Click::Status).unwrap();
        let r = shown.rect(node).unwrap();
        let middle = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        (shown, node, middle)
    }

    /// A page between the bars of a phone whose helper runs, too low for its whole list.
    fn page(screen: Screen) -> (Shown, Built) {
        let mut model = Mobile::default();
        model.unlocked();
        model.status.helper.state = Some(AgentState::default());
        model.go(screen);
        tree(&model, Part::Body, 320.0)
    }

    #[test]
    fn a_page_built_again_goes_on_where_the_person_is() {
        let at = |shown: &Shown| shown.scroll_offset(shown.scrollers()[0]).unwrap();
        let (mut old, _) = page(Screen::Apps);
        let list = old.scrollers()[0];
        old.set_scroll_offset(list, 120.0).unwrap();
        let (mut new, _) = page(Screen::Apps);
        assert_eq!((at(&old), at(&new)), (120.0, 0.0));
        new.go_on(&old, false);
        assert_eq!(at(&new), 120.0);
        let (mut new, _) = page(Screen::Apps);
        new.go_on(&old, true);
        assert_eq!(at(&new), 0.0, "what is new stands at the top");
        // the helper's field: only when it had the keyboard before
        let (mut old, built) = page(Screen::Helper);
        let (mut new, field) = page(Screen::Helper);
        new.go_on(&old, false);
        assert_eq!(new.focused(), None);
        old.focus(built.ask.unwrap()).unwrap();
        new.go_on(&old, false);
        assert_eq!(new.focused(), field.ask);
    }

    #[test]
    fn a_tap_during_which_the_tree_is_built_again_stays_a_tap() {
        let (mut old, _, pos) = bar(80);
        let button = PointerButton::Primary;
        old.handle(Event::PointerDown { pos, button });
        let (mut new, node, pos) = bar(79);
        let held = old.held_nodes();
        assert!(!held.is_empty(), "the finger holds the status part");
        let pairs: Vec<_> = held
            .iter()
            .map(|id| (*id, new.same_node(&old, *id)))
            .collect();
        new.carry_input(&old, |id| {
            pairs.iter().find(|(o, _)| *o == id).and_then(|(_, n)| *n)
        });
        let actions = new.handle(Event::PointerUp { pos, button }).actions;
        assert!(actions
            .iter()
            .any(|a| a.node == node && a.kind == ActionKind::Activated));
    }
}
