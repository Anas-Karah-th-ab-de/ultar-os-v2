//! What stands in place of a page that was not opened: that it was not, why, and what the person
//! can do about it (boards BrowserRefused, BrowserUnreachable, BrowserLocalOffer,
//! BrowserCertificate, BrowserCertificateClock, BrowserCertificateHome).

use super::View;
use crate::engine::certificate::Flaw;
use crate::privacy::gate::sites::Why;
use std::net::IpAddr;
use ultar_i18n::{session, tz, Date, Translator};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{BarEdge, Button, ButtonVariant, Card, EmptyState, Label};

/// How wide the reason stands when it takes several lines, and the window has the room.
const TEXT_WIDTH: f32 = 560.0;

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
    /// The way back (`browser.refused.back`): the certificate of the site is not taken, and there
    /// is no way past it. Here is the device, if it is one of the home network.
    Back(Option<Device>),
}

/// A device in the home network whose certificate is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// It was opened by a name. At this address the browser takes the certificate it made itself
    /// (`browser.local.address`).
    Named(IpAddr),
    /// It was opened at its address, and shows another one than before.
    Changed,
}

/// The buttons of the card.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Buttons {
    /// Back.
    pub(super) leave: Option<NodeId>,
    /// What else it offers.
    pub(super) open: Option<NodeId>,
    /// The reason that takes several lines, and how wide it stands.
    says: Option<(NodeId, f32)>,
}

impl Buttons {
    /// The reason stands there whole, however narrow the window is.
    pub(super) fn fit(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        let wide = TEXT_WIDTH.min(ui.size().w);
        if let Some((says, stands)) = self.says.as_mut().filter(|(_, stands)| *stands != wide) {
            *stands = wide;
            ui.set_sizing(*says, Sizing::width(wide))?;
        }
        Ok(())
    }
}

/// The day of `moment` (seconds since 1970) as the person writes it.
fn day(moment: i64, tr: &Translator) -> String {
    let day = Date::from_unix_seconds(moment, tz::session_offset(moment));
    day.map_or_else(|_| String::new(), |day| session::date(day, tr))
}

/// Title and reason when the certificate of `host` is not taken.
fn certificate(tr: &Translator, host: &str, flaw: Flaw, device: Option<Device>) -> (Label, Label) {
    let own = Label::key("web.cert.title");
    let host = ("host", host);
    let plain = |key: &'static str| Label::key_with(key, &[host]);
    let reason = match (device, flaw) {
        (Some(Device::Named(ip)), _) => {
            Label::key_with("web.cert.device", &[("address", &ip.to_string())])
        }
        (Some(Device::Changed), _) => Label::key("web.cert.changed"),
        (None, Flaw::Clock { now, from }) => {
            let (today, from) = (day(now, tr), day(from, tr));
            let days = [host, ("today", &today), ("from", &from)];
            let reason = Label::key_with("web.cert.clock", &days);
            return (Label::key("web.cert.clock.title"), reason);
        }
        (None, Flaw::Expired { now, until }) => {
            let (today, until) = (day(now, tr), day(until, tr));
            let days = [host, ("today", &today), ("until", &until)];
            Label::key_with("web.cert.expired", &days)
        }
        (None, Flaw::Name) => plain("web.cert.name"),
        (None, Flaw::Issuer) => plain("web.cert.issuer"),
        (None, Flaw::Revoked) => plain("web.cert.revoked"),
        (None, Flaw::Weak) => plain("web.cert.weak"),
        (None, Flaw::Other) => plain("web.cert.other"),
    };
    (own, reason)
}

/// The card in place of a page whose certificate is not taken: the way back comes first.
fn add_certificate(
    ui: &mut Ui,
    place: NodeId,
    (title, reason): (Label, Label),
    device: Option<Device>,
) -> Result<Buttons, UiError> {
    let says = EmptyState::new(IconId::Warning, title).message(reason);
    let says = ui.add(place, says)?;
    let row = Flex::row().gap(Space::S8).main(MainAlign::Center);
    let row = ui.add(says, row)?;
    let back = Button::new(Label::key("web.back")).variant(ButtonVariant::Primary);
    let leave = Some(ui.add(row, back)?);
    let open = match device {
        Some(Device::Named(_)) => Some(ui.add(row, Button::new(Label::key("web.cert.address")))?),
        Some(Device::Changed) | None => None,
    };
    let says = Some((says, 0.0));
    Ok(Buttons { leave, open, says })
}

/// The card.
pub(super) fn add_refused(ui: &mut Ui, view: &View, why: Why) -> Result<Buttons, UiError> {
    let offer = view.offer;
    let middle = Flex::column()
        .main(MainAlign::Center)
        .cross(CrossAlign::Center);
    let root = ui.root();
    let place = Card::region(ColorRole::Surface, BarEdge::Top).flex(middle);
    let place = ui.add_sized(root, place, Sizing::grow(1))?;
    if let Why::Certificate(flaw) = why {
        let device = match offer {
            Offer::Back(device) => device,
            _ => None,
        };
        let host = crate::url::short_name(&view.address);
        let says = certificate(ui.translator(), &host, flaw, device);
        return add_certificate(ui, place, says, device);
    }
    let (icon, message) = match (why, offer) {
        (Why::Local, Offer::Home { first_page, .. }) => match first_page {
            false => (IconId::Block, "web.refused.home"),
            true => (IconId::Block, "web.refused.home.page"),
        },
        (Why::Local, _) => (IconId::Block, "web.refused.local"),
        (Why::Device, _) => (IconId::Block, "web.refused.device"),
        (Why::Outside, _) => (IconId::Block, "web.refused.outside"),
        (Why::Unreachable | Why::Certificate(_), _) => {
            (IconId::Warning, "web.refused.unreachable")
        }
    };
    let says = EmptyState::new(icon, Label::key("web.reader.failed"));
    let says = ui.add(place, says.message(Label::key(message)))?;
    let (name, waits) = match offer {
        Offer::Nothing | Offer::Back(_) => return Ok(Buttons::default()),
        Offer::Home { waits, .. } => ("web.refused.home.open", waits),
        Offer::NewTab => ("web.library.new_tab", false),
    };
    let button = ui.add(says, Button::new(Label::key(name)))?;
    ui.set_disabled(button, waits)?;
    Ok(Buttons {
        open: Some(button),
        ..Buttons::default()
    })
}
