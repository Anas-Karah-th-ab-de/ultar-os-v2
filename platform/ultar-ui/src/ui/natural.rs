//! How much room the names of a list need: for a sidebar that is as wide as its longest name.

use super::{NodeId, Ui, UiError};
use crate::layout::Sizing;
use crate::widgets::{MeasureCx, Widget};

impl Ui {
    /// The width each item of the navigation list `id` needs to show its name in full, with its
    /// icon, its paddings and the control at its end. The heavier letters of the chosen item
    /// are taken for every one, so a list as wide as this keeps its width when another is
    /// chosen.
    pub fn item_widths(&mut self, id: NodeId) -> Result<Vec<(NodeId, f32)>, UiError> {
        self.node(id)?;
        self.layout();
        let mut widths = Vec::new();
        for row in self.children(id).to_vec() {
            let Some(Widget::ListItem(item)) = self.widget(row) else {
                continue;
            };
            let item = item.clone();
            let control = self.children(row).first().copied();
            let control = control.and_then(|c| self.rect(c)).map_or(0.0, |r| r.w);
            let mut cx = MeasureCx {
                res: self.res.get_mut(),
                env: &self.env,
                tr: &self.tr,
                mode: self.mode,
            };
            widths.push((row, item.natural_width(&mut cx, control)));
        }
        Ok(widths)
    }

    /// The width (points) the list of the select `id` needs to show its options in full.
    pub(crate) fn popup_width(&mut self, id: NodeId) -> u16 {
        let Ok(select) = self.select(id).cloned() else {
            return 0;
        };
        let mut cx = MeasureCx {
            res: self.res.get_mut(),
            env: &self.env,
            tr: &self.tr,
            mode: self.mode,
        };
        select.popup_width(&mut cx).ceil() as u16
    }

    /// How much the children of the row `id` with `gap` between them lack of the room inside its
    /// `padding`; 0: all of them are inside.
    pub fn row_lacks(&mut self, id: NodeId, padding: f32, gap: f32) -> f32 {
        self.layout();
        let room = self.rect(id).map_or(0.0, |r| r.w) - 2.0 * padding;
        let parts = self.children(id).iter().filter_map(|c| self.rect(*c));
        let (count, wide) = parts.fold((0.0, 0.0), |(n, w), r| (n + 1.0, w + r.w));
        (wide + gap * f32::max(count - 1.0, 0.0) - room).max(0.0)
    }

    /// Gives a node another size than it was added with.
    pub fn set_sizing(&mut self, id: NodeId, sizing: Sizing) -> Result<(), UiError> {
        self.node_mut(id)?.sizing = sizing;
        self.invalidate_node(id);
        Ok(())
    }
}
