//! Where the window goes when something else asks: an address (`settings://<area>/<page>` of
//! the bar, the helper, the camera's QR code), and what stays where it was when a page is
//! built again – the control in use, the mark of the sidebar in view.

use super::App;
use crate::action::Act;
use crate::error::AppError;
use crate::state::SubPage;
use crate::update::{self, Outcome};
use ultar_bus::messages::net::NetCode;

impl App {
    /// Takes a pairing the camera read from a QR code (the launcher's `ULTAR_OPEN_URI`): the
    /// mesh page shows that it waits, and the dialog opens as soon as the device is in reach.
    pub fn offer_pairing(
        &mut self,
        join: ultar_bus::messages::mesh::PairJoin,
    ) -> Result<(), AppError> {
        update::offer_pairing(&mut self.state, join);
        let out =
            update::poll_pairing(&mut self.state, std::time::Instant::now()).unwrap_or(Outcome {
                rebuild: true,
                ..Outcome::default()
            });
        self.apply(out)
    }

    /// Takes a Wi-Fi network the camera read from a QR code: the dialog asks the person, nothing
    /// is joined before the yes. The password goes straight into the dialog's field; the state
    /// never holds it.
    pub fn offer_network(&mut self, net: &NetCode) -> Result<(), AppError> {
        let out = update::offer_network(&mut self.state, net);
        let asked = out.dialog;
        self.apply(out)?;
        let field = self.view.dialog_fields.last().copied();
        if let Some(field) = field.filter(|_| asked && !net.password.is_empty()) {
            let _ = self.ui.set_text(field, net.password.expose());
        }
        Ok(())
    }

    /// An address asked for while the window is open (`launcher.opening`): its page, and a pairing
    /// or a network it names. An address without a known page changes nothing.
    pub fn open_address(&mut self, uri: Option<&str>) -> Result<(), AppError> {
        let Some((uri, area)) = uri.and_then(|u| Some((u, crate::areas::area_of_uri(u)?))) else {
            return Ok(());
        };
        // what was typed into the search before would leave the asked page out of the sidebar
        if !std::mem::take(&mut self.state.query).is_empty() {
            if let Some(field) = self.view.search {
                let _ = self.ui.set_text(field, "");
            }
        }
        let out = Outcome {
            nav: true,
            ..update::open_area(&mut self.state, &mut self.ports, area)
        };
        self.apply(out)?;
        self.open_page(update::pages::of_uri(uri))?;
        if let Some(net) = NetCode::from_link(uri) {
            return self.offer_network(&net);
        }
        match ultar_bus::messages::mesh::PairJoin::from_link(uri) {
            Some(join) => self.offer_pairing(join),
            None => Ok(()),
        }
    }

    /// Opens a page below the open area (`settings://<area>/<page>`).
    pub fn open_page(&mut self, page: SubPage) -> Result<(), AppError> {
        if page == SubPage::None {
            return Ok(());
        }
        self.state.sub = page;
        update::load_page(&mut self.state, &mut self.ports);
        self.apply(Outcome {
            rebuild: true,
            ..Outcome::default()
        })
    }

    /// The page was built again after one of its controls was used: that control has the
    /// keyboard still (the next key, and the screen reader, go on from there). What the page now
    /// warns of stands below it and comes into view: at the lower edge of a phone nobody saw it.
    pub(super) fn focus_again(&mut self, used: Option<Act>) {
        if self.ui.focused().is_none() && self.state.dialog.is_none() {
            if let Some(node) = used.and_then(|act| self.view.node(act)) {
                let _ = self.ui.focus(node);
            }
            let warning = self.view.warning.filter(|(act, _)| used == Some(*act));
            if let Some((_, bar)) = warning {
                let _ = self.ui.scroll_into_view(bar);
            }
        }
    }

    /// The sidebar scrolls to the area that was opened from elsewhere (a link of a page, an
    /// address): its mark can be below the fold.
    pub fn marked_area_in_view(&mut self) {
        if let Some(item) = self.view.shell.node(Act::Area(self.state.area)) {
            let _ = self.ui.scroll_into_view(item);
        }
    }
}
