//! What an action of one of the shell's surfaces means: by the surface (bar, dock, desktop
//! background, banners) and the node's target; the password and the hidden network's name
//! are taken out of their fields here, a drop on the start surface finds its target node.

use super::DesktopApp;
use crate::shell::Outcome;
use crate::view::Target;
use ultar_surface::proto::SurfaceId;
use ultar_ui::event::ActionKind;

impl DesktopApp {
    pub(super) fn target(&self, id: SurfaceId, node: ultar_ui::ui::NodeId) -> Option<Target> {
        self.host.view(id).and_then(|v| v.target(node)).cloned()
    }

    pub(super) fn action(
        &mut self,
        id: SurfaceId,
        kind: &ActionKind,
        node: ultar_ui::ui::NodeId,
    ) -> Outcome {
        let Some(target) = self.target(id, node) else {
            return Outcome::none();
        };
        if self.is_bar(id) {
            self.opened_from(id);
            return self.shell.on_bar(&target, kind);
        }
        if self.is_panel(id) {
            return self.shell.on_surface(&target, kind);
        }
        if self.is_background(id) {
            return self.shell.on_desk(&target, kind);
        }
        if self.is_figure(id) {
            return self.on_figure(kind);
        }
        if let Some(outcome) = super::watched::on_watched(&target, kind) {
            return outcome;
        }
        if self.banners.surface.is_some_and(|(b, _)| b == id) {
            return self.on_banner(&target, kind);
        }
        if target == Target::MeshToasts {
            return self.on_mesh_toast(kind);
        }
        self.popup_action(id, (kind, node), target)
    }

    /// The text of a field of surface `id`.
    fn field_text(&self, id: SurfaceId, node: ultar_ui::ui::NodeId) -> String {
        self.host
            .view(id)
            .and_then(|v| v.ui.text(node).ok())
            .unwrap_or_default()
            .to_owned()
    }

    /// An action of the open popup (sheets, menus, dialogs of the bar).
    fn popup_action(
        &mut self,
        id: SurfaceId,
        (kind, node): (&ActionKind, ultar_ui::ui::NodeId),
        target: Target,
    ) -> Outcome {
        match (kind, &target) {
            (ActionKind::MenuChosen(item), t)
                if !matches!(t, Target::AppItem(_) | Target::StartPin(_)) =>
            {
                self.shell.on_menu(*item)
            }
            // A pinned app dropped onto another one on the start surface.
            (
                ActionKind::DragEnded {
                    target: Some(onto), ..
                },
                Target::StartPin(_),
            ) => match self.target(id, *onto) {
                Some(onto) => self.shell.on_drop(&target, &onto),
                None => Outcome::none(),
            },
            (ActionKind::Closed, Target::Menu) => self.shell.close(),
            // The join dialog: the password goes from the field (wiped) into the call.
            (ActionKind::Activated, Target::JoinConnect)
            | (ActionKind::Submitted, Target::JoinPassword | Target::HiddenName) => {
                let secret = self.take_password(id);
                self.shell.join_with(secret)
            }
            (ActionKind::TextChanged, Target::HiddenName) => {
                let text = self.field_text(id, node);
                self.shell.on_hidden_name(&text)
            }
            (ActionKind::TextChanged, Target::RenameField) => {
                let text = self.field_text(id, node);
                self.shell.on_rename_text(&text)
            }
            (ActionKind::TextChanged, Target::SearchField) => {
                let text = self.field_text(id, node);
                self.shell.on_query(&text)
            }
            _ => self.shell.on_popup(&target, kind),
        }
    }
}
