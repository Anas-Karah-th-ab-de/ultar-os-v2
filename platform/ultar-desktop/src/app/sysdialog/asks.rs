//! What the services and the apps ask, taken from the bus: each question with its caller, and
//! who may ask what (the bus policy says so before; refused here as well).

use super::{DialogApp, WINDOWS_WITHIN_MS};
use crate::dialog::Question;
use crate::ports::AuthPort;
use ultar_bus::messages::agent_memory::AskForget;
use ultar_bus::messages::bluetooth::PairConfirm;
use ultar_bus::messages::docsign::AskDocSign;
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_bus::messages::print::AskPrint;
use ultar_bus::messages::sysdialog::{AskConsent, AskOwner, AskPermission, Authenticate};
use ultar_bus::messages::volumes_crypt::AskDrivePassword;
use ultar_bus::IncomingRequest;
use ultar_dialog_core::offer::Offer;
use ultar_dialog_core::ShareWindow;
use ultar_surface::proto::{Request, WindowEntry};

impl DialogApp {
    /// The questions of the services and the apps.
    pub(super) fn questions(&mut self) {
        while let Some(request) = self.offer.as_mut().and_then(Offer::next_question) {
            let caller = request.caller().to_owned();
            if let Ok(p) = request.decode::<AskPermission>() {
                let p = ultar_dialog_core::permission_from(p, &caller);
                self.ask(Question::Permission(p), Some(request));
            } else if let Ok(p) = request.decode::<PairConfirm>() {
                self.ask(Question::BtPair(p), Some(request));
            } else if let Ok(p) = request.decode::<AskHandoff>() {
                self.ask(Question::Handoff(p), Some(request));
                self.ask_windows();
            } else if let Ok(p) = request.decode::<AskDocSign>() {
                self.ask(Question::DocSign(p), Some(request));
            } else if let Ok(p) = request.decode::<AskPrint>() {
                self.ask(Question::Print(p), Some(request));
            } else if let Ok(p) = request.decode::<AskForget>() {
                self.ask_forget(p, request, &caller);
            } else if let Ok(a) = request.decode::<AskConsent>() {
                self.ask_consent(a, request, &caller);
            } else if let Ok(a) = request.decode::<AskOwner>() {
                self.ask_owner(a, request, &caller);
            } else if let Ok(p) = request.decode::<AskDrivePassword>() {
                let own = caller == ultar_dialog_core::DRIVE_SERVICE;
                self.ask_if(own, Question::DrivePassword(p), request);
            } else if let Ok(a) = request.decode::<Authenticate>() {
                self.refresh_admin();
                let a = ultar_dialog_core::authenticate_from(a, &caller);
                self.ask(Question::Authenticate(a), Some(request));
            } else {
                let _ = request.fail(ultar_bus::ErrorCode::UnknownMethod);
            }
        }
    }

    /// The question whether another device may see this one offers the windows, too.
    fn ask_windows(&mut self) {
        if self.dialogs.asks_to_view() && self.host.client.send(&Request::ListWindows).is_ok() {
            self.windows_until = Some(self.clock.now_ms() + WINDOWS_WITHIN_MS);
        }
    }

    /// The compositor's window list, the front one last.
    pub(super) fn windows(&mut self, list: Vec<WindowEntry>) {
        let shown = list.into_iter().rev().filter(|w| w.mapped);
        self.dialogs.share.offer(shown.map(|w| ShareWindow {
            id: w.id,
            app: w.app_id,
            title: w.title,
        }));
        self.windows_until = None;
        self.shown_as = None;
    }

    /// `sysdialog.memory_forget`: only Settings asks this (bus policy); anyone else is refused
    /// here as well.
    fn ask_forget(&mut self, p: AskForget, request: IncomingRequest, caller: &str) {
        let may = ultar_dialog_core::may_ask_forget(caller);
        self.ask_if(may, Question::Forget(p), request);
    }

    /// Asks when the caller `may`; refuses it otherwise (the bus policy does so before).
    fn ask_if(&mut self, may: bool, question: Question, request: IncomingRequest) {
        if may {
            self.ask(question, Some(request));
        } else {
            let _ = request.fail(ultar_bus::ErrorCode::PermissionDenied);
        }
    }

    /// `sysdialog.consent`: only the helper asks this (bus policy); anyone else is refused here as
    /// well – their actions need an administrator.
    fn ask_consent(&mut self, a: AskConsent, request: IncomingRequest, caller: &str) {
        if ultar_dialog_core::may_ask_consent(caller) {
            self.ask(Question::Consent(a), Some(request));
        } else {
            let _ = request.fail(ultar_bus::ErrorCode::PermissionDenied);
        }
    }

    /// `sysdialog.owner`: only voice control asks this (bus policy); anyone else is refused here
    /// as well.
    fn ask_owner(&mut self, a: AskOwner, request: IncomingRequest, caller: &str) {
        if !ultar_dialog_core::may_ask_owner(caller) {
            let _ = request.fail(ultar_bus::ErrorCode::PermissionDenied);
            return;
        }
        let users = self.ports.as_ref().and_then(|p| p.users().ok());
        let users = users.unwrap_or_default();
        self.dialogs.owner = ultar_dialog_core::owner_of(users, self.dialogs.in_front.as_deref());
        self.ask(Question::Owner(a), Some(request));
    }
}
