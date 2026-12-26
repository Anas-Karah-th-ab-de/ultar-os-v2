//! The list of all tabs (`browser.tabs`; draft board BrowserTabs): a sheet for a window in which
//! they do not all have room ([`super::bars`]). A click shows a tab, the button at the end of its
//! row closes it, and the list stays there to close more of them.

use super::bars::{close_name, tab_label};
use super::panels::{self, sheet_rows};
use super::View;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, Dialog, IconButton, Label, List, ListItem, Scroll};

/// The nodes of the list.
#[derive(Debug, Clone)]
pub struct TabList {
    /// The sheet.
    pub dialog: NodeId,
    pub(super) scroll: NodeId,
    /// (the tab, its "Close"), in the order of the strip.
    pub rows: Vec<(NodeId, NodeId)>,
    /// Close.
    pub close: NodeId,
}

/// What names the list and the button that opens it.
pub(super) fn name(tabs: usize) -> Label {
    Label::key_with("web.tab.all", &[("count", &tabs.to_string())])
}

/// Opens the list, the shown tab in view and under the keyboard.
pub fn open(ui: &mut Ui, view: &View) -> Result<TabList, UiError> {
    let title = || name(view.tabs.len());
    let dialog = ui.add(ui.root(), Dialog::sheet(title()))?;
    let scroll = ui.add_sized(dialog, Scroll::new().name(title()), sheet_rows(ui))?;
    let list = ui.add(scroll, List::new().name(title()))?;
    let mut rows = Vec::new();
    for (i, tab) in view.tabs.iter().enumerate() {
        let label = match &tab.title {
            Some(whole) => Label::data(whole),
            None => tab_label(tab),
        };
        let name = close_name(&label, ui);
        let mut item = ListItem::new(label);
        if tab.private {
            item = item.icon(IconId::Eye);
        }
        if i == view.active {
            item = item.selected();
        }
        let row = ui.add(list, item)?;
        rows.push((row, ui.add(row, IconButton::new(IconId::Close, name))?));
    }
    let end = ui.add(dialog, Flex::row().main(MainAlign::End))?;
    let close = ui.add(end, Button::new(Label::key("web.settings.close")))?;
    ui.set_cancel_action(dialog, Some(close))?;
    ui.open_dialog(dialog)?;
    if let Some((row, _)) = rows.get(view.active) {
        let _ = ui.focus(*row);
        ui.scroll_into_view(*row)?;
    }
    Ok(TabList {
        dialog,
        scroll,
        rows,
        close,
    })
}

impl TabList {
    /// The list fits the window also after that got another width.
    pub fn fit(&self, ui: &mut Ui) -> Result<(), UiError> {
        panels::fit_sheet(ui, self.scroll)
    }
}
