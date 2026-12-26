//! What the helper proposes by itself (`agent.suggestion`, OFFEN-PLAN 5.3b; board
//! HelperSuggestion): one card of the assistant among the notices, with "Do it" and "Not now". There
//! is never more than one; the helper takes it back when its time is over or the screen is
//! locked. It is nothing important: the banner goes after a few seconds as every other, the list
//! keeps it with its buttons, and while do not disturb is on it only waits there.

use super::apps::{named, UNKNOWN_APP_KEY};
use super::notes::LOCAL_IDS;
use super::services::Call;
use super::Desktop;
use crate::ports::bus::shell_id;
use ultar_bus::messages::agent_suggest::Suggestion;
use ultar_bus::messages::notify::{Action, Body, Category, Post, Posted, Urgency};
use ultar_bus::{Text, TextArg};
use ultar_ui::widgets::Label;

/// The number of the card among the shell's own notices (those count down from
/// [`LOCAL_IDS`] and never reach it).
pub const NOTE: u64 = LOCAL_IDS - 1024;
/// Who proposes: the assistant, with its name and sign.
const HELPER: &str = "org.ultar.helper";
/// The buttons.
const YES: &str = "suggest.yes";
const NO: &str = "suggest.no";

/// The words of a card with the name of the app it is about (the helper knows only its id);
/// `None`: an app nobody here knows.
fn worded(d: &Desktop, mut text: Text) -> Option<Text> {
    if text.key != "agent.suggest.open_app" {
        return Some(text);
    }
    let Some(TextArg::Verbatim(id)) = text.args.first() else {
        return None;
    };
    text.args = vec![match named(&d.catalog, &shell_id(id)).1 {
        Label::Key { key, .. } if key == UNKNOWN_APP_KEY => return None,
        Label::Key { key, .. } => TextArg::Key(key),
        Label::Data(name) => TextArg::Verbatim(name),
    }];
    Some(text)
}

/// The helper proposes something, or takes back what it proposed (number 0).
pub fn show(d: &mut Desktop, card: Suggestion, now: u64) {
    d.notes.dismiss(NOTE);
    d.overview.helper.suggestion = None;
    let Some(text) = worded(d, card.text).filter(|_| card.id != 0) else {
        return;
    };
    d.overview.helper.suggestion = Some(card.id);
    let button = |id: &str, key: &str| Action {
        id: id.to_owned(),
        label: Text::key(key),
    };
    d.notes.add(Posted {
        id: NOTE,
        timestamp_ms: now,
        sender: "system.shell".to_owned(),
        post: Post {
            urgency: Urgency::Normal,
            category: Category::System,
            app_id: HELPER.to_owned(),
            title: Text::key("desk.helper.suggestion"),
            body: Body::Localized(text),
            actions: vec![
                button(YES, "desk.helper.suggestion.yes"),
                button(NO, "desk.helper.suggestion.no"),
            ],
        },
        show: Default::default(),
    });
    if !d.values.dnd {
        d.notes.show_banner(NOTE, now);
    }
}

/// A button of the card, or its cross (`None`: as "Not now"): what the helper is told.
pub fn answered(d: &mut Desktop, action: Option<&str>) -> Option<Call> {
    d.notes.dismiss(NOTE);
    let id = d.overview.helper.suggestion.take()?;
    Some(Call::AnswerSuggestion(id, action == Some(YES)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    fn card(id: u64, app: &str) -> Suggestion {
        let text = Text::key("agent.suggest.open_app");
        Suggestion {
            id,
            text: text.with(TextArg::Verbatim(app.into())),
        }
    }

    #[test]
    fn one_card_names_the_app_and_goes_when_answered_or_taken_back() {
        let mut d = Desktop::new(Lang::De);
        show(&mut d, card(3, "files"), 1_000);
        let note = d.notes.list()[0].clone();
        let Body::Localized(text) = &note.body else {
            panic!("{:?}", note.body);
        };
        assert!(matches!(&text.args[..], [TextArg::Key(_)]), "{text:?}");
        let banners = |d: &Desktop, at| d.notes.banners(at).len();
        assert_eq!(
            (banners(&d, 1_000), banners(&d, 60_000)),
            (1, 0),
            "like any other"
        );
        assert_eq!(d.notes.list().len(), 1, "it waits in the list");
        show(&mut d, card(4, "editor"), 2_000);
        assert_eq!(d.notes.list().len(), 1, "never more than one");
        let yes = d.notes.action(NOTE, 0).unwrap();
        assert_eq!(
            answered(&mut d, Some(&yes)),
            Some(Call::AnswerSuggestion(4, true))
        );
        assert_eq!(answered(&mut d, Some(&yes)), None, "answered once");
        show(&mut d, card(5, "files"), 3_000);
        assert_eq!(
            answered(&mut d, None),
            Some(Call::AnswerSuggestion(5, false))
        );
        show(&mut d, card(6, "files"), 4_000);
        show(&mut d, Suggestion::default(), 5_000);
        assert!(d.notes.list().is_empty() && d.overview.helper.suggestion.is_none());
        // an app nobody knows is no proposal; in the quiet the card only waits in the list
        show(&mut d, card(7, "gone"), 6_000);
        assert!(d.notes.list().is_empty());
        d.values.dnd = true;
        show(&mut d, card(8, "files"), 7_000);
        assert_eq!((d.notes.list().len(), d.notes.banners(7_000).len()), (1, 0));
    }
}
