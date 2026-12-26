//! What can be done with a code (OFFEN-PLAN 9.11). A web address opens after a question that
//! names the site; a Wi-Fi network and the pairing of a device go to Settings, which ask there
//! again; everything else can be copied. Reading a code alone does nothing.

use crate::app::{spaced, CameraApp, Notice, Wish, SETTINGS};
use crate::code::Leads;
use crate::web::{Beware, WebAddress};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, SizeClass, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, InfoBar, Label, Text, Tone as Mark};

/// Most characters of an address the question shows; the name of the site stands above it whole.
const SHOWN: usize = 240;

fn beware_key(beware: Beware) -> &'static str {
    match beware {
        Beware::Plain => "camera.open.plain",
        Beware::Masked => "camera.open.masked",
        Beware::Letters => "camera.open.letters",
    }
}

/// The beginning of `whole`.
fn cut(whole: &str) -> String {
    let mut text: String = whole.chars().take(SHOWN).collect();
    if text.len() < whole.len() {
        text.push('…');
    }
    text
}

impl CameraApp {
    /// What the code read last leads to.
    fn leads(&self) -> Leads {
        let code = self.live.code.as_ref();
        code.map_or(Leads::Nowhere, |c| c.leads())
    }

    /// The web address the person is asked about.
    fn asked(&self) -> Option<WebAddress> {
        match self.leads() {
            Leads::Web(address) if self.live.ask => Some(address),
            _ => None,
        }
    }

    /// The buttons for the code read last. A text with a password or a pairing in it is not
    /// offered for the clipboard.
    pub(crate) fn build_code(&mut self, row: NodeId) -> Result<(), UiError> {
        use ButtonVariant::{Plain, Primary};
        match self.leads() {
            Leads::Pair(_) => self.nodes.code.pair = self.order(row, "camera.pair", Primary)?,
            Leads::Net(net) if net.joinable() => {
                self.nodes.code.join = self.order(row, "camera.net.join", Primary)?;
            }
            Leads::Net(_) => {}
            Leads::Web(_) => {
                self.nodes.code.copy = self.order(row, "camera.copy", Plain)?;
                self.nodes.code.open = self.order(row, "camera.open", Primary)?;
            }
            Leads::Nowhere => self.nodes.code.copy = self.order(row, "camera.copy", Primary)?,
        }
        Ok(())
    }

    /// The question before a web address is opened; `true` when it is shown. "Cancel" has the
    /// keyboard.
    pub(crate) fn build_question(&mut self) -> Result<bool, UiError> {
        let Some(address) = self.asked() else {
            self.live.ask = false;
            return Ok(false);
        };
        let title = Label::key("camera.open.title");
        let phone = self.ui.size_class() == SizeClass::Compact;
        let dialog = if phone {
            Dialog::sheet(title)
        } else {
            Dialog::new(title)
        };
        let root = self.ui.root();
        let dialog = dialog.flex(Flex::column().gap(Space::S12));
        let ask = self.ui.add(root, dialog)?;
        let large = TextSpec::title(TypeSize::S20)
            .weight(Weight::Semibold)
            .overflow(Overflow::Wrap);
        let host = Text::new(Label::data(&address.host)).spec(large);
        self.ui.add(ask, host)?;
        let whole = Label::data(&cut(&address.whole));
        let whole = Text::new(whole).color(ColorRole::TextMuted);
        self.ui.add(ask, whole)?;
        if let Some(beware) = address.beware() {
            let text = Label::key(beware_key(beware));
            self.ui.add(ask, InfoBar::new(Mark::Warning, text))?;
        }
        let no = Button::new(Label::key("camera.open.no"));
        let yes = Button::new(Label::key("camera.open.yes")).variant(ButtonVariant::Primary);
        // on a phone below one another over the whole width (board CompactCameraMic)
        let (no, yes) = if phone {
            let column = self.ui.add(ask, Flex::column().gap(Space::S8))?;
            let yes = self.ui.add(column, yes)?;
            (self.ui.add(column, no)?, yes)
        } else {
            let row = Flex::row().gap(Space::S8).main(MainAlign::End);
            let row = self.ui.add(ask, row.wrap())?;
            (self.ui.add(row, no)?, self.ui.add(row, yes)?)
        };
        self.ui.set_cancel_action(ask, Some(no))?;
        self.ui.open_dialog(ask)?;
        self.ui.focus(no)?;
        let code = &mut self.nodes.code;
        (code.ask, code.yes, code.no) = (Some(ask), Some(yes), Some(no));
        Ok(true)
    }

    /// The actions for a code; `true`: the action was one of them.
    pub(crate) fn code_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let (at, nodes) = (Some(a.node), &self.nodes.code);
        let pressed = a.kind == ActionKind::Activated;
        let away = a.kind == ActionKind::Closed && at == nodes.ask;
        if away || pressed && at == nodes.no {
            self.live.ask = false;
            self.say(Notice::Ready)?;
            return Ok(true);
        }
        if !pressed {
            return Ok(false);
        }
        let notice = if at == nodes.open {
            self.live.ask = true;
            Notice::Ready
        } else if at == nodes.yes {
            self.follow()
        } else if at == nodes.join || at == nodes.pair {
            self.open_settings()
        } else if at == nodes.copy {
            let text = self.live.code.as_ref().map(|c| c.copied());
            self.wish = text.map(Wish::Copy);
            Notice::Copied
        } else {
            return Ok(false);
        };
        self.say(notice)?;
        Ok(true)
    }

    /// The person said yes: the browser opens the address.
    fn follow(&mut self) -> Notice {
        let asked = self.asked();
        self.live.ask = false;
        match asked {
            Some(address) => {
                self.wish = Some(Wish::Web(address.whole));
                Notice::Opening(address.host)
            }
            None => Notice::Ready,
        }
    }

    /// Settings pair the device or join the network of the code; they ask before they do.
    fn open_settings(&mut self) -> Notice {
        let (uri, notice) = match self.leads() {
            Leads::Pair(join) => (join.link(), Notice::Pairing(spaced(&join.code))),
            Leads::Net(net) => match net.link() {
                Some(link) => (link, Notice::Joining(net.ssid)),
                None => return Notice::Ready,
            },
            Leads::Web(_) | Leads::Nowhere => return Notice::Ready,
        };
        let app = SETTINGS;
        self.wish = Some(Wish::Open { app, uri });
        notice
    }

    /// The browser did not come up (`Wish::Web`): the window says so.
    pub fn not_opened(&mut self) -> Result<(), UiError> {
        self.say(Notice::NotOpened)
    }
}
