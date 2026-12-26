//! Where the keyboard is, kept while the window is built anew (part of
//! [`crate::app::ImagesApp`]): a command that rebuilds the bars must not send the person who
//! works with the Tab key back to the first button.

use crate::app::ImagesApp;
use crate::app_cut::CutCommand;
use crate::app_leave::LeaveCommand;
use crate::app_show::ShowCommand;
use crate::command::Command;
use ultar_ui::ui::NodeId;

/// What has the focus, by what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Command(Command),
    /// The picture, while its text can be picked.
    Picture,
    Cut(CutCommand),
    Ratios,
    Show(ShowCommand),
    Times,
    Answer(LeaveCommand),
}

const CUT: [CutCommand; 4] = [
    CutCommand::Cancel,
    CutCommand::Turn,
    CutCommand::Whole,
    CutCommand::Apply,
];
const SHOW: [ShowCommand; 4] = [
    ShowCommand::Prev,
    ShowCommand::Pause,
    ShowCommand::Next,
    ShowCommand::End,
];
const ANSWERS: [LeaveCommand; 3] = [LeaveCommand::Cancel, LeaveCommand::Drop, LeaveCommand::Save];

impl ImagesApp {
    fn node_at(&self, spot: Spot) -> Option<NodeId> {
        match spot {
            Spot::Command(c) => self.button(c),
            Spot::Picture => self.picture,
            Spot::Cut(c) => self.cut_button(c),
            Spot::Ratios => self.cut_ratios(),
            Spot::Show(c) => self.show_button(c),
            Spot::Times => self.show_times(),
            Spot::Answer(c) => self.answer(c),
        }
    }

    /// What has the focus now.
    pub(crate) fn focus_spot(&self) -> Option<Spot> {
        let node = self.ui.focused()?;
        let commands = self.buttons.iter().map(|b| Spot::Command(b.1));
        let all = commands
            .chain(CUT.map(Spot::Cut))
            .chain(SHOW.map(Spot::Show))
            .chain(ANSWERS.map(Spot::Answer))
            .chain([Spot::Picture, Spot::Ratios, Spot::Times]);
        let mut all = all.filter(|s| self.node_at(*s) == Some(node));
        all.next()
    }

    /// Gives the focus back to `spot` in the new tree, unless something else took it.
    pub(crate) fn focus_back(&mut self, spot: Option<Spot>) {
        if self.ui.focused().is_some() {
            return;
        }
        if let Some(node) = spot.and_then(|s| self.node_at(s)) {
            // (a button that can do nothing now does not take it)
            let _ = self.ui.focus(node);
        }
    }
}
