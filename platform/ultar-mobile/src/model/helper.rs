//! The helper on the phone (board CompactHelper, OFFEN-PLAN 5.4): the conversation with it (the
//! one model of both shells, `ultar_shell_host::talk`), what it proposes by itself (5.3b), its
//! figure, and what the glow of the screen's edges is decided from.

use super::{Mobile, Note, Screen};
use crate::program::bus_map::shell_id;
use std::path::{Path, PathBuf};
use ultar_bus::messages::agent::{
    AgentState, Answer, Brain, Card, CardState, ACT_KEY, INCOGNITO_KEY,
};
use ultar_bus::messages::agent_suggest::Suggestion;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::{Text, TextArg};
use ultar_i18n::session::clock_key;
use ultar_shell_host::helper::{Glowing, Panels, INSET};
use ultar_shell_host::talk::{CardNote, Talk, MAX_ASK};
use ultar_ui::geom::Size;
use ultar_ui::widgets::FIGURE_EDGE;

/// What the sheet says when the person stopped waiting, and when no answer came.
pub const STOPPED: &str = "mobile.helper.stopped";
/// See [`STOPPED`].
pub const FAILED: &str = "mobile.helper.failed";
/// Examples of an empty conversation (catalog keys): one tap fills the field.
pub const EXAMPLES: [&str; 3] = [
    "mobile.helper.example.open",
    "mobile.helper.example.battery",
    "mobile.helper.example.dark",
];
/// The settings the phone follows for the helper.
pub const KEYS: [&str; 4] = [ACT_KEY, INCOGNITO_KEY, FIGURE_KEY, GLOW_KEY];
const FIGURE_KEY: &str = "assistant.figure";
const GLOW_KEY: &str = "assistant.glow";
/// The number of the shell's own notification with an answer that was asked for elsewhere (the
/// notification service counts up from 1 and never reaches it).
pub const ANSWER_NOTE: u64 = u64::MAX;

/// The figure as the person set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Figure {
    /// The person hid it (`assistant.figure` off).
    pub hidden: bool,
    /// Where the person moved it (top-left corner, screen points); `None`: its corner.
    pub at: Option<(i32, i32)>,
}

/// The helper as the phone's shell knows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Helper {
    /// The conversation.
    pub talk: Talk,
    /// The text in the field.
    pub query: String,
    /// What it can do right now (`agent.state`; `None`: it does not run).
    pub state: Option<AgentState>,
    /// The person let it act (`assistant.act`; `None`: not known – treated as off).
    pub acts: Option<bool>,
    /// Incognito (`assistant.incognito`): nothing of the requests is kept.
    pub incognito: bool,
    /// What it proposes now (`agent.suggestion`): the number and the words.
    pub proposed: Option<(u64, Text)>,
    /// Its figure.
    pub figure: Figure,
    /// Whether the edges of the screen glow (board HelperGlow).
    pub glow: Glowing,
}

impl Helper {
    /// Where it thinks.
    pub fn brain(&self) -> Option<&Brain> {
        self.state.as_ref().map(|s| &s.brain)
    }

    /// This phone's model is being loaded: the next answer waits for it.
    pub fn loading(&self) -> bool {
        let state = self.state.as_ref();
        state.is_some_and(|s| s.loading && s.brain == Brain::Local)
    }

    /// Text typed into the field.
    pub fn typed(&mut self, text: &str) {
        self.query = text.chars().take(MAX_ASK).collect();
    }

    /// "Send": the request that goes to the helper (`None`: nothing typed, or it is at another
    /// one, or it does not run).
    pub fn send(&mut self) -> Option<String> {
        self.state.as_ref()?;
        let asked = self.talk.ask(&self.query)?;
        self.query.clear();
        Some(asked)
    }

    /// The answer to `asked` (`None`: there was none); `false` when nobody waits for it here.
    pub fn answered(&mut self, asked: &str, answer: Option<Answer>) -> bool {
        match answer {
            Some(answer) => self.talk.answer(asked, answer),
            None => self.talk.failed(asked, FAILED),
        }
    }

    /// Follows one of [`KEYS`]; `false` for any other setting.
    pub fn setting(&mut self, key: &str, value: &SettingValue) -> bool {
        match (key, value) {
            (ACT_KEY, SettingValue::Flag(on)) => self.acts = Some(*on),
            (INCOGNITO_KEY, SettingValue::Flag(on)) => self.incognito = *on,
            (FIGURE_KEY, SettingValue::Flag(on)) => self.figure.hidden = !*on,
            (GLOW_KEY, SettingValue::Flag(on)) => self.glow.set_on(*on),
            _ => return false,
        }
        true
    }

    /// The home screen offers the way to the helper: it runs, or a model for it can be had.
    pub fn offered(&self, card: &super::assistant::ModelCard) -> bool {
        self.state.is_some() || card.wanted()
    }
}

/// The figure shows over the home screen and the apps: the helper runs and can think, the person
/// did not hide it, and no sheet of the shell is open.
pub fn figure_shown(m: &Mobile) -> bool {
    let helper = &m.status.helper;
    helper.state.is_some()
        && !helper.figure.hidden
        && !m.locked
        && m.screen == Screen::Home
        && !m.power_menu
        && helper.talk.thinks(helper.brain())
}

/// Where the figure is on a screen of `screen` points (top-left corner): where the person put
/// it, else at the end side above the favourites row (`dock`: its height with the bar).
pub fn figure_place(m: &Mobile, screen: Size, bars: Panels, dock: f32, rtl: bool) -> (f32, f32) {
    let corner = || {
        let x = if rtl {
            INSET
        } else {
            screen.w - INSET - FIGURE_EDGE
        };
        (x as i32, (screen.h - dock - INSET - FIGURE_EDGE) as i32)
    };
    let at = m.status.helper.figure.at.unwrap_or_else(corner);
    ultar_shell_host::helper::place(Some(at), screen, bars, rtl)
}

/// Where the person's place of the figure is kept: beside their arrangement of the home screen.
pub fn figure_file(home: Option<&Path>) -> Option<PathBuf> {
    home.map(|home| home.with_file_name("figure"))
}

/// Reads the kept place (`None`: never moved, or the file cannot be read).
pub fn load_figure(file: &Path) -> Option<(i32, i32)> {
    let small = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= 64);
    let text = small
        .then(|| std::fs::read_to_string(file).ok())
        .flatten()?;
    let (x, y) = text.trim().split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// Keeps where the person put it (written beside and moved into place).
pub fn save_figure(file: &Path, (x, y): (i32, i32)) -> bool {
    let part = file.with_extension("part");
    file.parent()
        .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
        && std::fs::write(&part, format!("{x} {y}\n")).is_ok()
        && std::fs::rename(&part, file).is_ok()
}

/// The words of a proposal with the name of the app it is about (the helper knows only its id);
/// `None`: an app this phone does not have.
fn worded(m: &Mobile, mut text: Text) -> Option<Text> {
    if text.key != "agent.suggest.open_app" {
        return Some(text);
    }
    let Some(TextArg::Verbatim(id)) = text.args.first() else {
        return None;
    };
    let app = m.app(&shell_id(id))?;
    text.args = vec![match &app.key {
        Some(key) => TextArg::Key(key.clone()),
        None => TextArg::Verbatim(app.name.clone()),
    }];
    Some(text)
}

/// The helper proposes something, or takes back what it proposed (number 0).
pub fn propose(m: &mut Mobile, card: Suggestion) {
    let text = Some(card.text).filter(|_| card.id != 0);
    let text = text.and_then(|text| worded(m, text));
    m.status.helper.proposed = text.map(|text| (card.id, text));
}

/// A card of the helper: the glow follows every request, and the answer to one that was asked
/// elsewhere (by voice, from another device) becomes a notification of the shell – what waits
/// for the person is the system dialog's own.
pub fn card(m: &mut Mobile, card: &Card, say: &dyn Fn(&Text) -> String) {
    let runs = matches!(card.state, CardState::Working | CardState::NeedsYou);
    m.status.helper.glow.request(card.id, runs, m.now_ms);
    if let CardNote::Said(text) = m.status.helper.talk.card(card) {
        m.dismiss(ANSWER_NOTE);
        let note = Note {
            id: ANSWER_NOTE,
            app: super::apps::ASSISTANT.to_owned(),
            sender: "system.shell".to_owned(),
            title: say(&Text::key("mobile.helper.title")),
            body: say(&text),
            time: m.now.map_or(String::new(), |now| {
                say(&Text::key(&clock_key(now.minute_of_day())))
            }),
            actions: Vec::new(),
        };
        m.notes.insert(0, note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size::new(360.0, 760.0);
    const BARS: Panels = Panels {
        top: 32.0,
        bottom: 48.0,
    };

    fn phone(brain: Brain) -> Mobile {
        let mut m = Mobile::default();
        m.unlocked();
        m.status.helper.state = Some(AgentState {
            brain,
            ..AgentState::default()
        });
        m
    }

    #[test]
    fn the_figure_shows_over_home_and_apps_and_never_over_a_sheet() {
        assert!(!figure_shown(&phone(Brain::Minimal)), "fixed commands only");
        let mut m = phone(Brain::Local);
        assert!(figure_shown(&m));
        for sheet in [Screen::Helper, Screen::Quick, Screen::Search] {
            m.go(sheet);
            assert!(!figure_shown(&m), "{sheet:?}");
        }
        m.go(Screen::Home);
        m.status
            .helper
            .setting("assistant.figure", &SettingValue::Flag(false));
        assert!(!figure_shown(&m), "hidden by the person");
        m.status
            .helper
            .setting("assistant.figure", &SettingValue::Flag(true));
        m.lock();
        assert!(!figure_shown(&m), "never on the lock screen");
        assert!(!figure_shown(&Mobile::default()), "no helper");
    }

    #[test]
    fn the_figure_rests_above_the_favourites_at_the_end_side_and_goes_where_it_was_put() {
        let mut m = phone(Brain::Local);
        let dock = 48.0 + 96.0;
        let (x, y) = figure_place(&m, SCREEN, BARS, dock, false);
        assert_eq!(
            (x, y),
            (
                360.0 - 16.0 - FIGURE_EDGE,
                760.0 - dock - 16.0 - FIGURE_EDGE
            )
        );
        assert_eq!(figure_place(&m, SCREEN, BARS, dock, true), (16.0, y));
        m.status.helper.figure.at = Some((900, 900));
        let end = figure_place(&m, SCREEN, BARS, dock, false);
        assert_eq!(
            end,
            (360.0 - FIGURE_EDGE, 760.0 - 48.0 - FIGURE_EDGE),
            "kept whole"
        );
        let dir = std::env::temp_dir().join(format!("ultar-phone-figure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = figure_file(Some(&dir.join("home"))).unwrap();
        assert_eq!(load_figure(&file), None);
        assert!(save_figure(&file, (12, -3)));
        assert_eq!(load_figure(&file), Some((12, -3)));
        std::fs::write(&file, "12").unwrap();
        assert_eq!(load_figure(&file), None, "a broken file is none");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_proposal_names_the_app_and_one_for_an_unknown_app_is_none() {
        let mut m = phone(Brain::Local);
        let open = |id: u64, app: &str| Suggestion {
            id,
            text: Text::key("agent.suggest.open_app").with(TextArg::Verbatim(app.into())),
        };
        propose(&mut m, open(3, "files"));
        let (id, text) = m.status.helper.proposed.clone().unwrap();
        assert!(
            id == 3 && matches!(&text.args[..], [TextArg::Key(_)]),
            "{text:?}"
        );
        propose(&mut m, Suggestion::default());
        assert_eq!(m.status.helper.proposed, None, "taken back");
        propose(&mut m, open(4, "gone"));
        assert_eq!(m.status.helper.proposed, None);
    }

    #[test]
    fn an_answer_asked_for_elsewhere_becomes_one_notification() {
        let mut m = phone(Brain::Local);
        let done = |id: u64, words: &str| Card {
            id,
            state: CardState::Done,
            text: Text::key("agent.says").with(TextArg::Verbatim(words.into())),
            ..Card::default()
        };
        let say = |t: &Text| match t.args.first() {
            Some(TextArg::Verbatim(words)) => words.clone(),
            _ => t.key.clone(),
        };
        card(&mut m, &done(1, "It is **40**."), &say);
        card(&mut m, &done(2, "Done."), &say);
        let mine: Vec<&str> = m.notes.iter().map(|n| n.body.as_str()).collect();
        assert_eq!(mine, ["Done."], "the latest one");
        // the one asked here is in the sheet, not in the list
        m.dismiss(ANSWER_NOTE);
        m.status.helper.typed("mute");
        assert_eq!(m.status.helper.send().as_deref(), Some("mute"));
        card(&mut m, &done(3, "Muted."), &say);
        assert!(m.notes.is_empty());
        assert!(m.status.helper.answered("mute", None));
        assert_eq!(m.status.helper.talk[0].said.as_ref().unwrap().key, FAILED);
    }
}
