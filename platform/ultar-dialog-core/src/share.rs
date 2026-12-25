//! The two things an accepted offer of another device carries besides "yes"
//! (`sysdialog.handoff`): what the other device may see (remote view: the whole screen or
//! one window), and the compositor's token for the press on Accept, with which the app that
//! opens what arrived takes the keyboard.

use crate::{Answer, Dialogs, Question};
use ultar_bus::messages::mesh::Stage;
use ultar_bus::messages::mesh_dialog::HandoffDecision;

/// Most windows offered, the front one first; one further back is brought forward first.
pub const MAX_WINDOWS: usize = 8;
/// Longest wait for the compositor's token; the answer then leaves without it.
pub const TOKEN_WAIT_MS: u64 = 500;

/// A window the person may let the other device see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareWindow {
    /// Its id in the compositor.
    pub id: u32,
    /// Id of its app (a hint of the app itself).
    pub app: String,
    /// Its title.
    pub title: String,
}

/// What the other device may see.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Share {
    /// The windows of this device.
    pub windows: Vec<ShareWindow>,
    /// The chosen window; `None`: the whole screen.
    pub chosen: Option<u32>,
}

impl Share {
    /// The windows to choose from, the front one first.
    pub fn offer(&mut self, windows: impl IntoIterator<Item = ShareWindow>) {
        self.windows = windows.into_iter().take(MAX_WINDOWS).collect();
        let there = |id: &u32| self.windows.iter().any(|w| w.id == *id);
        self.chosen = self.chosen.filter(there);
    }

    /// Takes choice `index`: 0 the whole screen, then the windows.
    pub fn choose(&mut self, index: usize) {
        let window = index.checked_sub(1).and_then(|i| self.windows.get(i));
        self.chosen = window.map(|w| w.id);
    }

    /// The index of what is chosen ([`Share::choose`]).
    pub fn index(&self) -> usize {
        let chosen = |w: &ShareWindow| Some(w.id) == self.chosen;
        self.windows.iter().position(chosen).map_or(0, |i| i + 1)
    }
}

/// An accepted offer that waits for the compositor's token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    id: u64,
    decision: HandoffDecision,
    until_ms: u64,
}

impl Dialogs {
    /// The question shown now is whether another device may see and operate this one.
    pub fn asks_to_view(&self) -> bool {
        match self.current().map(|e| &e.question) {
            Some(Question::Handoff(p)) => p.stage == Stage::RemoteView,
            _ => false,
        }
    }

    /// "Yes" to the offer shown now, with the window the person chose.
    pub fn accept_offer(&self) -> Answer {
        let window = self.share.chosen.filter(|_| self.asks_to_view());
        Answer::Handoff(HandoffDecision {
            window,
            ..HandoffDecision::plain(true)
        })
    }

    /// The accepted offer `id` waits for the token the compositor was just asked for.
    pub fn hold(&mut self, id: u64, decision: HandoffDecision, now_ms: u64) {
        let until_ms = now_ms.saturating_add(TOKEN_WAIT_MS);
        self.held = Some(Held {
            id,
            decision,
            until_ms,
        });
    }

    /// The compositor's token (0: none) for the accepted offer: its answer may leave.
    pub fn token(&mut self, token: u64) -> Option<(u64, HandoffDecision)> {
        let held = self.held.take()?;
        let decision = HandoffDecision {
            activation_token: Some(token).filter(|t| *t != 0),
            ..held.decision
        };
        Some((held.id, decision))
    }

    /// The accepted offer whose token never came: its answer leaves without.
    pub fn token_late(&mut self, now_ms: u64) -> Option<(u64, HandoffDecision)> {
        let late = self.held.as_ref().is_some_and(|h| now_ms >= h.until_ms);
        late.then(|| self.token(0)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::mesh::DeviceKind;
    use ultar_bus::messages::mesh_dialog::AskHandoff;

    fn window(id: u32) -> ShareWindow {
        ShareWindow {
            id,
            app: "org.ultar.files".into(),
            title: format!("window {id}"),
        }
    }

    fn asked(stage: Stage) -> Dialogs {
        let mut d = Dialogs::default();
        let question = Question::Handoff(AskHandoff {
            from_name: "Laptop".into(),
            from_kind: DeviceKind::Desktop,
            title: String::new(),
            app: String::new(),
            size: None,
            stage,
            draft: false,
        });
        d.ask(1, question, 0);
        d
    }

    #[test]
    fn the_choice_is_the_screen_until_the_person_takes_a_window() {
        let mut d = asked(Stage::RemoteView);
        d.share.offer((1..=12).map(window));
        assert_eq!(d.share.windows.len(), MAX_WINDOWS);
        let yes = HandoffDecision::plain(true);
        assert_eq!(d.accept_offer(), Answer::Handoff(yes));
        d.share.choose(3);
        assert_eq!((d.share.chosen, d.share.index()), (Some(3), 3));
        let one = HandoffDecision {
            window: Some(3),
            ..yes
        };
        assert_eq!(d.accept_offer(), Answer::Handoff(one));
        // the window closed meanwhile: the screen again, never another window
        d.share.offer([window(4), window(5)]);
        assert_eq!((d.share.chosen, d.share.index()), (None, 0));
        d.share.choose(1);
        d.share.choose(0);
        assert_eq!(d.share.chosen, None);
        d.share.choose(99);
        assert_eq!(d.share.chosen, None);
    }

    #[test]
    fn a_choice_never_reaches_the_next_question_or_an_offer_of_a_file() {
        let mut d = asked(Stage::RemoteView);
        d.share.offer([window(7)]);
        d.share.choose(1);
        d.dismiss();
        let again = asked(Stage::RemoteView).queue.remove(0).question;
        d.ask(2, again, 0);
        assert_eq!(d.share, Share::default());
        let mut file = asked(Stage::File);
        file.share.offer([window(7)]);
        file.share.choose(1);
        let yes = Answer::Handoff(HandoffDecision::plain(true));
        assert_eq!(file.accept_offer(), yes);
    }

    #[test]
    fn an_accepted_offer_leaves_with_the_token_or_after_a_moment_without() {
        let mut d = asked(Stage::State);
        let yes = HandoffDecision::plain(true);
        d.hold(1, yes, 1000);
        assert_eq!(d.token_late(1000 + TOKEN_WAIT_MS - 1), None);
        let activation_token = Some(42);
        let with = HandoffDecision {
            activation_token,
            ..yes
        };
        assert_eq!(d.token(42), Some((1, with)));
        assert_eq!(d.token(43), None, "once");
        d.hold(2, yes, 1000);
        assert_eq!(d.token(0), Some((2, yes)), "the compositor gave none");
        d.hold(3, yes, 1000);
        assert_eq!(d.token_late(1000 + TOKEN_WAIT_MS), Some((3, yes)));
        assert_eq!(d.token_late(9000), None);
    }
}
