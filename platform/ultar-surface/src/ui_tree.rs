//! The app's side of the operating tree (`proto::tree`): what the widget tree announces
//! ([`Ui::a11y_tree`]) becomes the nodes a reader in another process gets, when the compositor
//! asks for them, and the screen reader's actions reach the widgets. Every program that shows
//! an [`Ui`] has it: an app window ([`super::UiWindow`]) and the shells (`ultar-shell-host`)
//! hand their events to a [`TreeTeller`] and let it answer.

use crate::client::{Client, ClientError};
use crate::proto::{
    tree_parts, Event, Rect, Request, SurfaceId, TreeAction, TreeEvent, TreeNode, TreeRequest,
    TreeRole, TreeStates, MAX_TREE_NODES,
};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};
use ultar_ui::event::Action;
use ultar_ui::ui::{A11yNode, NodeId, Role, Ui};
use ultar_ui::widgets::Label;

/// Shortest time between two looks at the own tree while a change is waited for.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// Answers the compositor's questions for the tree of one surface.
#[derive(Debug, Default)]
pub struct TreeTeller {
    /// The tree asked for: its number, and whether only a changed one is wanted.
    wanted: Option<(u32, bool)>,
    /// The tree told last (a fingerprint).
    told: Option<u64>,
    /// When the own tree was looked at last.
    looked: Option<Instant>,
    /// Something was drawn since then.
    changed: bool,
}

impl TreeTeller {
    /// Takes an event about the surface's tree. What the screen reader operates leaves its
    /// actions in [`Ui::take_actions`]; the answer is then the serial of the person's key
    /// press, for requests made in response.
    pub fn handle(&mut self, event: &TreeEvent, ui: &mut Ui) -> Option<u32> {
        match event {
            TreeEvent::Wanted { tree, change, .. } => {
                self.wanted = Some((*tree, *change));
                self.changed = true;
                None
            }
            TreeEvent::Act {
                node,
                part,
                act,
                serial,
                ..
            } => {
                operate(ui, *node, *part, *act);
                Some(*serial)
            }
            _ => None,
        }
    }

    /// Tells the tree if it is wanted (a change: if there is one). Called before drawing: what
    /// changed is about to be painted.
    pub fn tell(
        &mut self,
        client: &mut Client,
        surface: SurfaceId,
        ui: &mut Ui,
    ) -> Result<(), ClientError> {
        let Some((tree, change)) = self.wanted else {
            return Ok(());
        };
        self.changed |= ui.needs_paint();
        if change && (!self.changed || self.rest().is_some()) {
            return Ok(());
        }
        (self.looked, self.changed) = (Some(Instant::now()), false);
        let nodes = nodes(ui);
        let print = fingerprint(&nodes);
        if change && self.told == Some(print) {
            return Ok(());
        }
        (self.told, self.wanted) = (Some(print), None);
        for (nodes, end) in tree_parts(nodes) {
            client.send(&Request::Tree(TreeRequest::Nodes {
                surface,
                tree,
                nodes,
                end,
            }))?;
        }
        Ok(())
    }

    /// How long until the own tree is looked at again (`None`: nothing waits for it).
    pub fn wake(&self) -> Option<Duration> {
        let (_, change) = self.wanted?;
        (change && self.changed).then(|| self.rest().unwrap_or_default())
    }

    /// The rest of the pause after the last look.
    fn rest(&self) -> Option<Duration> {
        let since = self.looked?.elapsed();
        LOOK_EVERY.checked_sub(since).filter(|r| !r.is_zero())
    }
}

impl super::UiWindow {
    /// Takes a question for the window's tree or an action of the screen reader (`None`:
    /// another event). What it operated comes with the tree's own actions.
    pub(super) fn treed(&mut self, event: &Event) -> Option<Vec<Action>> {
        let Event::Tree(event) = event else {
            return None;
        };
        // What the screen reader pressed is the person's doing: a copy needs its serial.
        let serial = self.app.tree.handle(event, &mut self.ui);
        self.serial = serial.unwrap_or(self.serial);
        Some(Vec::new())
    }

    /// Tells the window's tree when the compositor waits for it.
    pub(super) fn tell_tree(&mut self) -> Result<(), ClientError> {
        let surface = self.window.surface();
        self.app.tree.tell(&mut self.client, surface, &mut self.ui)
    }

    /// How long the window may sleep: until the widget tree or a wanted tree is due.
    pub(super) fn sleep(&self) -> Option<Duration> {
        let now_ms = self.started.elapsed().as_millis() as u64;
        let due = |at: u64| Duration::from_millis(at.saturating_sub(now_ms));
        let ui = self.ui.next_wake().map(due);
        [ui, self.app.tree.wake()].into_iter().flatten().min()
    }
}

fn operate(ui: &mut Ui, node: u64, part: Option<u32>, act: TreeAction) {
    let Some(id) = ui.node_from_bits(node) else {
        return;
    };
    let part = part.map(|p| p as usize);
    match act {
        TreeAction::Focus => {
            ui.a11y_focus(id);
        }
        TreeAction::Press => ui.a11y_press(id, part),
        TreeAction::Show => ui.a11y_show(id, part),
    }
}

fn fingerprint(nodes: &[TreeNode]) -> u64 {
    let mut h = DefaultHasher::new();
    for n in nodes {
        (
            n.node, n.part, n.role, n.states, n.level, n.position, n.caret,
        )
            .hash(&mut h);
        n.rect.hash(&mut h);
        (&n.name, &n.value, &n.description, &n.error, &n.label).hash(&mut h);
    }
    h.finish()
}

/// The nodes of `ui` as a reader in another process gets them: in reading order, every text in
/// the language of the window.
pub fn nodes(ui: &mut Ui) -> Vec<TreeNode> {
    let tree = ui.a11y_tree();
    let ui: &Ui = ui;
    let names: HashMap<(NodeId, Option<usize>), &Label> = tree
        .iter()
        .filter_map(|n| Some(((n.id, n.part), n.name.as_ref()?)))
        .collect();
    tree.iter()
        .take(MAX_TREE_NODES)
        .map(|n| {
            let mut out = TreeNode::new(n.id.to_bits(), role(n.role), place(n));
            let say = |label: Option<&Label>| {
                label.map_or_else(String::new, |l| spoken(&l.resolve(ui.translator())))
            };
            out.part = n.part.and_then(|p| u32::try_from(p).ok());
            out.states = states(n).with(TreeStates::OFFSCREEN, !ui.a11y_in_view(n));
            out.name = say(n.name.as_ref());
            out.value = say(n.value.as_ref());
            out.description = say(n.description.as_ref());
            out.error = say(n.error.as_ref());
            let from = n.labelled_by.map(|by| (by, n.labelled_by_part));
            out.label = say(from.and_then(|key| names.get(&key).copied()));
            out.level = n.state.level.map_or(0, |l| l.min(255) as u8);
            out.position = n.position.map_or((0, 0), |(at, of)| (at as u32, of as u32));
            out.caret = ui.a11y_caret(n).map(|(a, b)| (a as u32, b as u32));
            out.without_secret()
        })
        .collect()
}

/// A text without the marks that only order it on the screen (data in a sentence stands
/// between isolates): what is read, compared and spoken.
fn spoken(text: &str) -> String {
    text.replace(ultar_ui::text::is_bidi_control, "")
}

fn place(n: &A11yNode) -> Rect {
    let r = n.rect;
    let size = |v: f32| v.max(0.0).ceil() as u32;
    Rect::new(r.x.floor() as i32, r.y.floor() as i32, size(r.w), size(r.h))
}

fn states(n: &A11yNode) -> TreeStates {
    let s = &n.state;
    TreeStates::default()
        .with(TreeStates::FOCUSED, s.focused)
        .with(TreeStates::FOCUSABLE, n.focusable)
        .with(TreeStates::DISABLED, s.disabled)
        .with(TreeStates::PRESSED, s.pressed)
        .with(TreeStates::BUSY, s.busy)
        .with(TreeStates::INVALID, s.invalid)
        .with(TreeStates::CHECKED, s.checked == Some(true) && !s.mixed)
        .with(TreeStates::UNCHECKED, s.checked == Some(false) && !s.mixed)
        .with(TreeStates::MIXED, s.mixed)
        .with(TreeStates::OPEN, s.expanded == Some(true))
        .with(TreeStates::CLOSED, s.expanded == Some(false))
        .with(TreeStates::SELECTED, s.selected == Some(true))
}

/// The wire's word for a role of the toolkit: both lists have the same order.
fn role(role: Role) -> TreeRole {
    let at = Role::ALL.iter().position(|r| *r == role);
    at.and_then(|i| TreeRole::ALL.get(i).copied())
        .unwrap_or(TreeRole::Group)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::{InputMode, ThemeKind};
    use ultar_ui::widgets::{Button, Row, Switch, Table, TextField};
    use ultar_ui::{Lang, Size};

    fn ui() -> Ui {
        let env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let tr = ultar_i18n::Translator::empty(Lang::Ar);
        Ui::new(env, InputMode::Pointer, Size::new(400.0, 300.0), tr).unwrap()
    }

    #[test]
    fn the_wires_roles_are_the_toolkits() {
        assert_eq!(Role::ALL.len(), TreeRole::ALL.len());
        for (ours, wire) in Role::ALL.iter().zip(TreeRole::ALL) {
            assert_eq!(ours.name_key(), wire.name_key());
            assert_eq!(role(*ours), *wire);
        }
    }

    #[test]
    fn a_window_is_told_with_its_labels_and_without_its_password() {
        let mut ui = ui();
        let root = ui.root();
        let row = ui.add(root, Row::new(Label::data("Bluetooth"))).unwrap();
        ui.add(row, Switch::new(Label::data("bt"), true)).unwrap();
        let secret = TextField::password(Label::data("Kennwort")).text("geheim-4711");
        ui.add(root, secret).unwrap();
        let save = ui.add(root, Button::new(Label::data("Sichern"))).unwrap();
        ui.set_disabled(save, true).unwrap();
        let columns = vec![Label::data("Name"), Label::data("Größe")];
        let table = Table::new(Label::data("Dateien"), columns)
            .rows(vec![vec![Label::data("a.txt"), Label::data("12")]]);
        ui.add(root, table).unwrap();
        let told = nodes(&mut ui);
        let find = |role| told.iter().find(|n| n.role == role).unwrap();
        let switch = find(TreeRole::Switch);
        assert_eq!(
            (switch.name.as_str(), switch.label.as_str()),
            ("bt", "Bluetooth")
        );
        assert!(switch.states.has(TreeStates::CHECKED));
        assert_eq!(find(TreeRole::PasswordField).value, "");
        assert!(told.iter().all(|n| !n.value.contains("geheim")));
        let save = told.iter().find(|n| n.name == "Sichern").unwrap();
        assert!(save.states.has(TreeStates::DISABLED));
        let cells: Vec<(&str, &str)> = told
            .iter()
            .filter(|n| n.role == TreeRole::Cell)
            .map(|n| (n.label.as_str(), n.name.as_str()))
            .collect();
        assert_eq!(cells, [("Name", "a.txt"), ("Größe", "12")]);
    }
}
