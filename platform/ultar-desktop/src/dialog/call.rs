//! The incoming-call band of the system dialog service (`Role::CallScreen`, right
//! `ui.call-screen` of the fixed rights file): who calls, "Answer" and "Decline". It follows
//! `call.state`: shown while a call rings or waits, gone as soon as none does. The name and
//! the number are data from the network, shown as plain text.

use crate::view::{new_ui, Look, Target, View};
use ultar_bus::messages::call::{Answer, CallState, Decline, Others, MAX_NAME_LEN};
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Button, ButtonVariant, Label, Text};

/// The size the band is built for before the compositor names one.
pub const FIRST_SIZE: Size = Size::new(800.0, 180.0);

/// The call the band is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ring {
    /// Identifier of the call (`call.answer`, `call.decline`).
    pub id: u32,
    /// The caller's name, or the number when no name is known (empty: unknown caller).
    pub who: String,
    /// Rings while another call is going on.
    pub waiting: bool,
}

/// What a button of the band asks of the call service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallAction {
    /// `call.answer`.
    Answer(Answer),
    /// `call.decline`.
    Decline(Decline),
}

/// The band's state: the call that rings here, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallBand {
    ring: Option<Ring>,
    /// The call whose button was pressed: its band is gone until the service says more.
    handled: Option<u32>,
}

impl CallBand {
    /// The call to show (`None`: no band).
    pub fn ring(&self) -> Option<&Ring> {
        self.ring.as_ref().filter(|r| self.handled != Some(r.id))
    }

    /// A new `call.state`: the first call that rings or waits is shown; true when the band
    /// changed.
    pub fn set(&mut self, state: &CallState) -> bool {
        let before = self.ring().cloned();
        self.ring = state
            .calls
            .iter()
            .find(|c| c.phase.is_incoming())
            .map(|c| Ring {
                id: c.id,
                who: shown_name(c.name.as_deref().unwrap_or(&c.number)),
                waiting: matches!(c.phase, ultar_bus::messages::call::Phase::Waiting),
            });
        let rings = |id: u32| self.ring.as_ref().is_some_and(|r| r.id == id);
        if self.handled.is_some_and(|id| !rings(id)) {
            self.handled = None;
        }
        before.as_ref() != self.ring()
    }

    /// A button of the band was pressed: the request for the call service. The band goes at
    /// once (one press, one request). A waiting call is answered by holding the other one.
    pub fn press(&mut self, target: &Target) -> Option<CallAction> {
        let id = self.ring()?.id;
        let action = match target {
            Target::CallAnswer => CallAction::Answer(Answer {
                id,
                others: Others::Hold,
            }),
            Target::CallDecline => CallAction::Decline(Decline { id }),
            _ => return None,
        };
        self.handled = Some(id);
        Some(action)
    }

    /// The call service did not take the request for `id`: the band comes back, so the
    /// person can try again.
    pub fn failed(&mut self, id: u32) {
        if self.handled == Some(id) {
            self.handled = None;
        }
    }
}

/// A name or number as the band shows it: no control characters, what nobody sees is seen,
/// bounded.
fn shown_name(raw: &str) -> String {
    let name: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_LEN)
        .collect();
    plain_name(name.trim()).into_owned()
}

/// The band's tree in `size`: caption and caller above the buttons, or all in one row when
/// the band is too low for that.
pub fn build(ring: &Ring, size: Size, look: Look, tr: &Translator) -> Result<View, UiError> {
    let mut stacked = tree(ring, size, look, tr, false)?;
    if stacked.ui.content_size().h <= size.h {
        return Ok(stacked);
    }
    tree(ring, size, look, tr, true)
}

fn tree(
    ring: &Ring,
    size: Size,
    look: Look,
    tr: &Translator,
    in_a_row: bool,
) -> Result<View, UiError> {
    let mut ui = new_ui(look, size, tr)?;
    ui.set_background(ColorRole::Raised);
    let (flex, gap, names) = if in_a_row {
        (Flex::row(), Space::S24, CrossAlign::Start)
    } else {
        (Flex::column(), Space::S16, CrossAlign::Center)
    };
    ui.set_root_flex(
        flex.padding(Padding::all(Space::S16))
            .gap(gap)
            .main(MainAlign::Center)
            .cross(CrossAlign::Center),
    );
    let mut view = View::new(ui);
    let root = view.ui.root();
    let who = view
        .ui
        .add(root, Flex::column().gap(Space::S4).cross(names))?;
    let caption = if ring.waiting {
        "dialog.call.waiting"
    } else {
        "dialog.call.incoming"
    };
    let caption = Text::new(Label::key(caption)).spec(TextSpec::new(TypeSize::S15));
    view.ui.add(who, caption.color(ColorRole::TextMuted))?;
    let name = if ring.who.is_empty() {
        Label::key("dialog.call.unknown")
    } else {
        Label::data(&ring.who)
    };
    let strong = TextSpec::new(TypeSize::S20).weight(Weight::Semibold);
    view.ui.add(who, Text::new(name).spec(strong))?;
    let row = view.ui.add(root, Flex::row().gap(Space::S12))?;
    let decline = Button::new(Label::key("dialog.call.decline")).variant(ButtonVariant::Danger);
    let decline = view.ui.add(row, decline)?;
    view.mark_about(decline, Target::CallDecline, ring.id.into());
    let answer = Button::new(Label::key("dialog.call.answer")).variant(ButtonVariant::Primary);
    let answer = view.ui.add(row, answer)?;
    view.mark_about(answer, Target::CallAnswer, ring.id.into());
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::call::{CallInfo, Direction, Media, Phase, Way};

    fn call(id: u32, phase: Phase, name: Option<&str>) -> CallInfo {
        CallInfo {
            id,
            way: Way::Ultar,
            direction: Direction::Incoming,
            number: "UOS-4821-7730".into(),
            name: name.map(str::to_owned),
            phase,
            media: Media::default(),
            encrypted: true,
            active_since_ms: None,
            safety: None,
            key_changed: false,
        }
    }

    fn state(calls: Vec<CallInfo>) -> CallState {
        CallState {
            calls,
            ..CallState::default()
        }
    }

    #[test]
    fn the_band_shows_only_a_call_that_rings_or_waits() {
        let mut band = CallBand::default();
        assert!(!band.set(&state(Vec::new())) && band.ring().is_none());
        assert!(band.set(&state(vec![call(3, Phase::Ringing, Some("Samer"))])));
        let ring = band.ring().unwrap();
        assert_eq!(
            (ring.id, ring.who.as_str(), ring.waiting),
            (3, "Samer", false)
        );
        // The same state again changes nothing (no rebuild).
        assert!(!band.set(&state(vec![call(3, Phase::Ringing, Some("Samer"))])));
        for phase in [Phase::Active, Phase::Held, Phase::Dialing, Phase::Alerting] {
            band.set(&state(vec![call(3, Phase::Ringing, None)]));
            assert!(band.set(&state(vec![call(3, phase, None)])), "{phase:?}");
            assert!(band.ring().is_none(), "{phase:?}");
        }
        // A second call while talking: the waiting one is shown, by its number.
        let both = vec![call(3, Phase::Active, None), call(4, Phase::Waiting, None)];
        assert!(band.set(&state(both)));
        let ring = band.ring().unwrap();
        assert_eq!((ring.id, ring.who.as_str()), (4, "UOS-4821-7730"));
        assert!(ring.waiting);
        // Over (the caller gave up): the band goes.
        assert!(band.set(&state(Vec::new())) && band.ring().is_none());
    }

    #[test]
    fn a_press_asks_the_call_service_once_and_the_band_goes() {
        let mut band = CallBand::default();
        assert_eq!(band.press(&Target::CallAnswer), None, "nothing rings");
        band.set(&state(vec![call(7, Phase::Ringing, None)]));
        assert_eq!(band.press(&Target::Deny), None, "not a button of the band");
        let answer = Answer {
            id: 7,
            others: Others::Hold,
        };
        assert_eq!(
            band.press(&Target::CallAnswer),
            Some(CallAction::Answer(answer))
        );
        assert!(band.ring().is_none(), "gone at once");
        assert_eq!(band.press(&Target::CallDecline), None, "one request only");
        // Another state while the call still rings does not bring the band back ...
        assert!(!band.set(&state(vec![call(7, Phase::Ringing, None)])));
        // ... a refused request does.
        band.failed(7);
        assert_eq!(band.ring().map(|r| r.id), Some(7));
        assert_eq!(
            band.press(&Target::CallDecline),
            Some(CallAction::Decline(Decline { id: 7 }))
        );
        band.set(&state(Vec::new()));
        // The next call rings again, also with the same id.
        assert!(band.set(&state(vec![call(7, Phase::Ringing, None)])));
        assert!(band.ring().is_some());
    }

    #[test]
    fn names_from_the_network_are_bounded_plain_text() {
        let long = "x".repeat(500);
        let mut band = CallBand::default();
        band.set(&state(vec![call(1, Phase::Ringing, Some(&long))]));
        assert_eq!(band.ring().unwrap().who.chars().count(), MAX_NAME_LEN);
        band.set(&state(vec![call(1, Phase::Ringing, Some("Sa\u{7}mer\n"))]));
        assert_eq!(band.ring().unwrap().who, "Samer");
    }
}
