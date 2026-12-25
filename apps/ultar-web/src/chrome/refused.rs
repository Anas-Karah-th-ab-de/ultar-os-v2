//! What stands in place of a page that was not opened: that it was not, why, and what the person
//! can do about it (boards BrowserRefused, BrowserUnreachable, BrowserLocalOffer).

use crate::privacy::gate::sites::Why;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{BarEdge, Button, Card, EmptyState, Label};

/// What the card offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Offer {
    /// Nothing.
    #[default]
    Nothing,
    /// To open the address in the home network (`browser.local.open`).
    Home {
        /// A page or another app named it: only the device's first page is opened.
        first_page: bool,
        /// It is looked up, or the system dialog asks about it.
        waits: bool,
    },
    /// To open the address in a tab of its own (`browser.local.outside`): a page of the home
    /// network leads out of it.
    NewTab,
}

/// The card; what it returns is its button.
pub(super) fn add_refused(ui: &mut Ui, why: Why, offer: Offer) -> Result<Option<NodeId>, UiError> {
    let middle = Flex::column()
        .main(MainAlign::Center)
        .cross(CrossAlign::Center);
    let root = ui.root();
    let place = Card::region(ColorRole::Surface, BarEdge::Top).flex(middle);
    let place = ui.add_sized(root, place, Sizing::grow(1))?;
    let (icon, message) = match (why, offer) {
        (Why::Local, Offer::Home { first_page, .. }) => match first_page {
            false => (IconId::Block, "web.refused.home"),
            true => (IconId::Block, "web.refused.home.page"),
        },
        (Why::Local, _) => (IconId::Block, "web.refused.local"),
        (Why::Device, _) => (IconId::Block, "web.refused.device"),
        (Why::Outside, _) => (IconId::Block, "web.refused.outside"),
        (Why::Unreachable, _) => (IconId::Warning, "web.refused.unreachable"),
    };
    let says = EmptyState::new(icon, Label::key("web.reader.failed"));
    let says = ui.add(place, says.message(Label::key(message)))?;
    let (name, waits) = match offer {
        Offer::Nothing => return Ok(None),
        Offer::Home { waits, .. } => ("web.refused.home.open", waits),
        Offer::NewTab => ("web.library.new_tab", false),
    };
    let button = ui.add(says, Button::new(Label::key(name)))?;
    ui.set_disabled(button, waits)?;
    Ok(Some(button))
}
