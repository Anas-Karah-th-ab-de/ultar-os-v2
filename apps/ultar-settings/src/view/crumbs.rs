//! The breadcrumb above a page below an area (UI plan §3.4): "Start › Area › Page", the first
//! two clickable; on wide windows only (a compact page has its back button).

use super::{k, Cx};
use crate::action::Act;
use crate::areas::AREAS;
use crate::state::SubPage;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Icon, Text};

/// Catalog key of the last crumb: the page below the area.
fn page_key(sub: SubPage) -> Option<&'static str> {
    Some(match sub {
        // "What the helper knows" has its own back button in its head (board HelperMemory)
        SubPage::None | SubPage::HelperMemory => return None,
        SubPage::Developer => "app.settings.developer.title",
        SubPage::AppTest => "app.settings.apptest.title",
        SubPage::NightLight => "app.settings.crumb.night",
        SubPage::MeshDevice => "app.settings.crumb.device",
        SubPage::ForeignApp | SubPage::NotifyApp(_) => "app.settings.crumb.app",
        SubPage::Troubleshoot => "app.settings.fix.title",
        SubPage::HelperFlows => "app.settings.flows.page",
        SubPage::NetRules => "app.settings.net.rules",
        SubPage::NetVpn => "app.settings.net.vpn",
        SubPage::NetShare => "app.settings.net.share",
    })
}

/// Adds the breadcrumb when the open page lies below an area.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(page) = page_key(cx.state.sub) else {
        return Ok(());
    };
    if super::shell::compact(cx.ui) {
        return Ok(());
    }
    let area = AREAS.get(cx.state.area).copied().unwrap_or(AREAS[0]);
    let flex = Flex::row().gap(Space::S4).cross(CrossAlign::Center).wrap();
    let row = cx.ui.add(content, flex)?;
    let quiet = |key: &str| Button::new(k(key)).variant(ButtonVariant::Quiet);
    cx.act(row, quiet("app.settings.crumb.home"), Act::Crumb(0))?;
    separator(cx, row)?;
    cx.act(row, quiet(&area.label_key()), Act::Crumb(1))?;
    separator(cx, row)?;
    cx.ui
        .add(row, Text::new(k(page)).color(ColorRole::TextMuted))?;
    Ok(())
}

/// The arrow between two crumbs (it points forward in the reading direction).
fn separator(cx: &mut Cx<'_>, row: NodeId) -> Result<(), UiError> {
    let icon = Icon::new(IconId::Forward)
        .small()
        .color(ColorRole::TextMuted);
    cx.ui.add(row, icon)?;
    Ok(())
}
