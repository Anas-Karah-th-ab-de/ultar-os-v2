//! How a node, a window and a change read aloud: the name first, then what it is, its states,
//! its value, where it stands among the others, what is wrong with it and its explanation. The
//! names of roles and states are those of the toolkit (`ui.role.*`, `ui.state.*`); texts of the
//! apps are spoken as they are.

use crate::echo::Echo;
use crate::script::steers;
use ultar_i18n::{Arg, Lang, Translator};
use ultar_surface::proto::{TreeNode, TreeRole, TreeStates, TreeSurface, TreeWindow};

/// The reader's own texts.
pub const PART: ultar_i18n::Part = ultar_i18n::part!();

/// Longest line spoken at once (characters); a longer text goes on with the next line.
pub const MAX_LINE: usize = 1200;

/// The words in one language.
#[derive(Debug)]
pub struct Words {
    tr: Translator,
}

/// Roles that say nothing by themselves: their text or their place among the others is enough.
fn silent(role: TreeRole) -> bool {
    matches!(
        role,
        TreeRole::Text
            | TreeRole::Row
            | TreeRole::ListItem
            | TreeRole::TableRow
            | TreeRole::Cell
            | TreeRole::Option
            | TreeRole::Group
            | TreeRole::ScrollArea
            | TreeRole::Document
            | TreeRole::Badge
            | TreeRole::Status
            | TreeRole::Banner
    )
}

/// Fields the person writes in.
pub fn is_field(role: TreeRole) -> bool {
    matches!(
        role,
        TreeRole::TextField | TreeRole::SearchField | TreeRole::PasswordField
    )
}

/// `true` for a role that is said although it has no name (a button without one is a fault worth
/// hearing).
fn said_without_name(role: TreeRole) -> bool {
    is_field(role)
        || matches!(
            role,
            TreeRole::Button
                | TreeRole::Switch
                | TreeRole::Select
                | TreeRole::Slider
                | TreeRole::Checkbox
                | TreeRole::Radio
                | TreeRole::MenuItem
                | TreeRole::Tab
        )
}

/// A name with the signs that steer its direction taken out.
fn clean(text: &str) -> String {
    let said: String = text.chars().filter(|c| !steers(*c)).collect();
    said.trim().to_owned()
}

impl Words {
    /// The words in `lang`.
    pub fn new(lang: Lang) -> Words {
        let mut tr = Translator::new(lang);
        // both are built in; a language pack brings its own beside them
        let _ = tr.add_part(&ultar_ui::ui::TOOLKIT_PART);
        let _ = tr.add_part(&PART);
        Words { tr }
    }

    /// The language spoken in.
    pub fn lang(&self) -> Lang {
        self.tr.lang()
    }

    /// The text `key`.
    pub fn text(&self, key: &str) -> String {
        clean(&self.tr.t(key))
    }

    /// The text `key` with one value in it.
    pub fn with(&self, key: &str, name: &str, value: &str) -> String {
        clean(&self.tr.t_args(key, &[(name, Arg::Str(value))]))
    }

    fn position(&self, n: &TreeNode) -> String {
        let (at, of) = (n.position.0.to_string(), n.position.1.to_string());
        let args = [("at", Arg::Str(&at)), ("of", Arg::Str(&of))];
        clean(&self.tr.t_args("reader.position", &args))
    }

    fn states(&self, n: &TreeNode) -> Vec<String> {
        n.state_keys().iter().map(|k| self.text(k)).collect()
    }

    /// Whether there is anything to say of `n`.
    pub fn says(&self, n: &TreeNode) -> bool {
        let words = [&n.name, &n.value, &n.label, &n.error];
        words.iter().any(|t| !clean(t).is_empty()) || said_without_name(n.role)
    }

    /// Everything about `n` (empty: nothing to say).
    pub fn node(&self, n: &TreeNode) -> String {
        if !self.says(n) {
            return String::new();
        }
        let (name, label) = (clean(&n.name), clean(&n.label));
        let mut out = Vec::new();
        if label != name {
            out.push(label);
        }
        out.push(name);
        if !silent(n.role) {
            out.push(self.text(n.role.name_key()));
        }
        if n.level > 0 {
            out.push(self.with("reader.level", "level", &n.level.to_string()));
        }
        out.extend(self.states(n));
        out.push(self.value(n));
        if n.position.1 > 1 {
            out.push(self.position(n));
        }
        if !clean(&n.error).is_empty() {
            out.push(self.with("reader.error", "text", &clean(&n.error)));
        }
        out.push(clean(&n.description));
        join(out)
    }

    fn value(&self, n: &TreeNode) -> String {
        let value = clean(&n.value);
        let empty = value.is_empty() && is_field(n.role) && n.role != TreeRole::PasswordField;
        if empty {
            self.text("reader.empty")
        } else if value == clean(&n.name) {
            String::new()
        } else {
            value
        }
    }

    /// What changed in place about the focused `n` (a switch turned, another option, a slider).
    pub fn change(&self, was: &TreeNode, n: &TreeNode) -> String {
        let mut out = Vec::new();
        if was.name != n.name {
            out.push(clean(&n.name));
        }
        if was.value != n.value {
            out.push(self.value(n));
        }
        let shown = TreeStates::KNOWN & !(TreeStates::FOCUSED | TreeStates::OFFSCREEN);
        if (was.states.0 ^ n.states.0) & shown & !TreeStates::PRESSED != 0 {
            out.extend(self.states(n));
        }
        if was.error != n.error && !clean(&n.error).is_empty() {
            out.push(self.with("reader.error", "text", &clean(&n.error)));
        }
        join(out)
    }

    /// Which surface it is: the window's title, a system dialog, the lock screen.
    pub fn window(&self, w: &TreeWindow) -> String {
        let kind = match w.kind {
            TreeSurface::Window => "reader.window",
            TreeSurface::Dialog => "reader.dialog",
            TreeSurface::Panel => "reader.panel",
            TreeSurface::Sheet => "reader.sheet",
            TreeSurface::Lock => "reader.lock",
            TreeSurface::Call => "reader.call",
            TreeSurface::Keyboard => "reader.keyboard",
            TreeSurface::Desktop => "reader.desktop",
            TreeSurface::Notice => "reader.notice",
        };
        // only a window's title is told; the others are the system's own surfaces
        let title = match w.kind {
            TreeSurface::Window => clean(&w.title),
            _ => String::new(),
        };
        join(vec![title, self.text(kind)])
    }

    /// The name of a character: a letter is itself, signs and spaces have a word.
    pub fn letter(&self, c: Option<char>) -> String {
        let key = match c {
            None => "reader.char.end",
            Some(' ' | '\u{A0}') => "reader.char.space",
            Some('\n') => "reader.char.line",
            Some('\t') => "reader.char.tab",
            Some(c) if c.is_uppercase() => {
                let small: String = c.to_lowercase().collect();
                return self.with("reader.char.capital", "char", &small);
            }
            Some(c) => return c.to_string(),
        };
        self.text(key)
    }

    /// What a change of a text field reads as (empty: nothing).
    pub fn echo(&self, e: &Echo) -> String {
        match e {
            Echo::Nothing => String::new(),
            Echo::Char(c) => self.letter(*c),
            Echo::Words(t) if t.trim().is_empty() => self.text("reader.blank"),
            Echo::Words(t) => cut(t),
            Echo::Deleted(t) => {
                let mut chars = t.chars();
                let what = match (chars.next(), chars.next()) {
                    (Some(c), None) => self.letter(Some(c)),
                    _ => cut(t),
                };
                self.with("reader.deleted", "text", &what)
            }
            Echo::Selected(t) => self.with("reader.selected", "text", &cut(t)),
        }
    }
}

/// The first [`MAX_LINE`] characters.
fn cut(text: &str) -> String {
    clean(&text.chars().take(MAX_LINE).collect::<String>())
}

fn join(parts: Vec<String>) -> String {
    let said: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    cut(&said.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_surface::proto::Rect;

    fn node(role: TreeRole, name: &str) -> TreeNode {
        let mut n = TreeNode::new(1, role, Rect::default());
        n.name = name.into();
        n
    }

    #[test]
    fn a_node_says_name_role_state_value_and_place() {
        let w = Words::new(Lang::En);
        let mut switch = node(TreeRole::Switch, "Night light");
        switch.states = TreeStates(TreeStates::CHECKED | TreeStates::FOCUSED);
        switch.label = "Night light".into();
        assert_eq!(w.node(&switch), "Night light, switch, on");
        let mut item = node(TreeRole::ListItem, "report.pdf");
        item.position = (3, 12);
        assert_eq!(w.node(&item), "report.pdf, 3 of 12");
        let mut cell = node(TreeRole::Cell, "12 KB");
        cell.label = "Size".into();
        assert_eq!(w.node(&cell), "Size, 12 KB");
        assert_eq!(w.node(&node(TreeRole::Group, "")), "");
        assert!(!w.says(&node(TreeRole::ScrollArea, "")));
        assert_eq!(w.node(&node(TreeRole::Button, "")), "button");
    }

    #[test]
    fn fields_say_that_they_are_empty_and_a_password_only_that_it_is_one() {
        for lang in [Lang::Ar, Lang::De, Lang::En] {
            let w = Words::new(lang);
            let field = node(TreeRole::TextField, "Name");
            let empty = w.text("reader.empty");
            assert!(w.node(&field).ends_with(&empty), "{lang:?}");
            let secret = node(TreeRole::PasswordField, "Kennwort");
            assert!(!w.node(&secret).contains(&empty), "{lang:?}");
            let mut wrong = field.clone();
            wrong.error = "zu kurz".into();
            assert!(w.node(&wrong).contains("zu kurz"), "{lang:?}");
        }
    }

    #[test]
    fn every_text_is_there_in_the_three_languages() {
        let file = |lang: &str| -> Vec<String> {
            let path = format!("{}/locales/{lang}.ftl", env!("CARGO_MANIFEST_DIR"));
            let text = std::fs::read_to_string(path).unwrap();
            let keys = text.lines().filter_map(|l| l.split_once(" = "));
            keys.map(|(k, _)| k.to_owned()).collect()
        };
        let (ar, de, en) = (file("ar"), file("de"), file("en"));
        assert!(ar.len() > 30 && ar == de && de == en);
    }

    #[test]
    fn letters_have_names() {
        let w = Words::new(Lang::De);
        assert_eq!(w.letter(Some('a')), "a");
        assert_eq!(w.letter(Some('A')), "a groß");
        assert_eq!(w.letter(Some(' ')), "Leerzeichen");
        assert_eq!(w.echo(&Echo::Deleted("x".into())), "x gelöscht");
    }
}
