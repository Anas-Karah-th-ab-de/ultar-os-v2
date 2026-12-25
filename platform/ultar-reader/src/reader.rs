//! What is spoken when: pure logic without a clock, sound or bus. A new surface says what it is
//! and what has the focus; the focus moving says where it went; a value or a state changing
//! under the focus says only that; a message that appears is said after it. The person's own
//! keys walk through the elements in reading order, operate them and read on.

use crate::echo::echo;
use crate::keys::Command;
use crate::words::{is_field, Words};
use std::collections::HashSet;
use ultar_i18n::Lang;
use ultar_surface::proto::{
    TreeAction, TreeNode, TreeRole, TreeStates, TreeSurface, TreeWindow, WholeTree,
};

/// Most elements read in one go.
const MAX_READ: usize = 400;
/// Most texts of a dialog said when it opens.
const MAX_INTRO: usize = 12;

/// What the service does for the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// Speak `line`; with `stop` whatever is being said ends first.
    Say {
        /// The line.
        line: String,
        /// Interrupts.
        stop: bool,
    },
    /// Speak these characters one by one.
    Spell(Vec<String>),
    /// Be silent.
    Hush,
    /// Operate a node of the tree with this number.
    Act {
        /// The tree.
        tree: u32,
        /// The node and its part.
        node: (u64, Option<u32>),
        /// What to do.
        act: TreeAction,
    },
    /// On or off (Super+Alt+S).
    Switch,
    /// Faster (`true`) or slower.
    Rate(bool),
}

type Id = (u64, Option<u32>);

fn id(n: &TreeNode) -> Id {
    (n.node, n.part)
}

fn say(line: String) -> Out {
    Out::Say { line, stop: true }
}

fn then(line: String) -> Out {
    Out::Say { line, stop: false }
}

/// The screen reader's mind.
#[derive(Debug)]
pub struct Reader {
    words: Words,
    tree: Option<WholeTree>,
    /// The element the reader stands on.
    at: Option<Id>,
    /// The reader itself moved the focus there: its arrival is not news.
    led: Option<Id>,
    /// The character of the element the side keys came to.
    letter: usize,
    /// What was said last, for "again".
    last: Vec<String>,
}

impl Reader {
    /// A reader that speaks `lang`.
    pub fn new(lang: Lang) -> Reader {
        Reader {
            words: Words::new(lang),
            tree: None,
            at: None,
            led: None,
            letter: 0,
            last: Vec::new(),
        }
    }

    /// The words it speaks with.
    pub fn words(&self) -> &Words {
        &self.words
    }

    /// Speaks `lang` from now on.
    pub fn set_lang(&mut self, lang: Lang) {
        if self.words.lang() != lang {
            self.words = Words::new(lang);
        }
    }

    /// Nothing is read any more (switched off): it forgets what it read.
    pub fn forget(&mut self) {
        (self.tree, self.at, self.led) = (None, None, None);
        self.last.clear();
    }

    fn nodes(&self) -> &[TreeNode] {
        self.tree.as_ref().map_or(&[], |t| t.nodes.as_slice())
    }

    fn index(&self, of: Option<Id>) -> Option<usize> {
        let of = of?;
        self.nodes().iter().position(|n| id(n) == of)
    }

    fn here(&self) -> Option<&TreeNode> {
        self.index(self.at).and_then(|i| self.nodes().get(i))
    }

    /// Keeps what is said for "again" and drops empty lines.
    fn out(&mut self, all: Vec<Out>) -> Vec<Out> {
        let mut said = Vec::new();
        let mut out = Vec::new();
        for o in all {
            match &o {
                Out::Say { line, .. } if line.is_empty() => continue,
                Out::Say { line, .. } => said.push(line.clone()),
                _ => {}
            }
            out.push(o);
        }
        if !said.is_empty() {
            self.last = said;
        }
        out
    }

    /// The compositor has nothing to read (no window, no dialog has the keys).
    pub fn nothing(&mut self) {
        (self.tree, self.at, self.led) = (None, None, None);
    }

    /// The tree of the surface that has the keys, whole.
    pub fn tree(&mut self, tree: WholeTree) -> Vec<Out> {
        let before = self.tree.replace(tree);
        let Some(now) = &self.tree else {
            return Vec::new();
        };
        let same = before
            .as_ref()
            .is_some_and(|b| same_surface(&b.window, &now.window));
        let focus = focused(&now.nodes).map(id);
        let out = match before.filter(|_| same) {
            Some(before) => self.changed(&before, focus),
            None => self.opened(focus),
        };
        self.out(out)
    }

    /// Another surface: what it is, the words of a dialog, and where the focus stands.
    fn opened(&mut self, focus: Option<Id>) -> Vec<Out> {
        (self.at, self.led, self.letter) = (focus, None, 0);
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let mut out = vec![say(self.words.window(&tree.window))];
        if !tree.told {
            out.push(then(self.words.text("reader.no_tree")));
            return out;
        }
        if tree.window.kind != TreeSurface::Window {
            out.extend(self.intro(0, focus));
        }
        let start = self.here().or_else(|| {
            let mut nodes = tree.nodes.iter();
            nodes.find(|n| self.words.says(n))
        });
        if let Some(n) = start {
            out.push(then(self.words.node(n)));
        }
        if self.at.is_none() {
            self.at = start.map(id);
        }
        out
    }

    /// The texts of a dialog from node `from` on, up to the focus.
    fn intro(&self, from: usize, focus: Option<Id>) -> Vec<Out> {
        let texts =
            |n: &&TreeNode| matches!(n.role, TreeRole::Text | TreeRole::Alert | TreeRole::Status);
        let nodes = self.nodes().iter().skip(from);
        let nodes = nodes.take_while(|n| Some(id(n)) != focus);
        let lines = nodes.filter(texts).map(|n| self.words.node(n));
        lines
            .filter(|l| !l.is_empty())
            .take(MAX_INTRO)
            .map(then)
            .collect()
    }

    /// The same surface, told again.
    fn changed(&mut self, before: &WholeTree, focus: Option<Id>) -> Vec<Out> {
        let was = focused(&before.nodes);
        let mut out = Vec::new();
        let old: HashSet<Id> = before.nodes.iter().map(id).collect();
        let dialog = |n: &TreeNode| {
            matches!(
                n.role,
                TreeRole::Dialog | TreeRole::AlertDialog | TreeRole::Menu
            ) && !old.contains(&id(n))
        };
        let dialog = self.nodes().iter().position(dialog);
        if let Some(i) = dialog {
            out.push(say(self.words.node(&self.nodes()[i])));
            out.extend(self.intro(i + 1, focus));
        }
        let moved = focus != was.map(id);
        if moved {
            self.letter = 0;
            if focus.is_some() {
                self.at = focus;
            }
            let led = std::mem::take(&mut self.led);
            if let Some(n) = self.here().filter(|_| focus.is_some() && led != focus) {
                let line = self.words.node(n);
                out.push(if out.is_empty() {
                    say(line)
                } else {
                    then(line)
                });
            }
        } else if let (Some(was), Some(n)) = (was, self.index(focus).map(|i| &self.nodes()[i])) {
            out.extend(self.in_place(was, n));
        }
        if self.index(self.at).is_none() {
            self.at = focus;
        }
        out.extend(self.messages(before));
        out
    }

    /// The focused element changed where it is.
    fn in_place(&self, was: &TreeNode, n: &TreeNode) -> Option<Out> {
        let text = is_field(n.role) || (n.part.is_some() && n.caret.is_some());
        if text && n.role != TreeRole::PasswordField {
            let e = echo(&was.value, was.caret, &n.value, n.caret);
            let line = self.words.echo(&e);
            if !line.is_empty() {
                return Some(say(line));
            }
        }
        let line = if text {
            String::new()
        } else {
            self.words.change(was, n)
        };
        let line = match was.error == n.error {
            true => line,
            false => self.words.change(was, n),
        };
        (!line.is_empty()).then(|| say(line))
    }

    /// Messages that were not there before (a warning, "Saved").
    fn messages(&self, before: &WholeTree) -> Vec<Out> {
        let live = |n: &&TreeNode| matches!(n.role, TreeRole::Alert | TreeRole::Status);
        let read = |n: &TreeNode| self.words.node(n);
        let old: HashSet<String> = before.nodes.iter().filter(live).map(read).collect();
        let now = self.nodes().iter().filter(live).map(read);
        let new = now.filter(|line| !line.is_empty() && !old.contains(line));
        new.take(MAX_INTRO).map(then).collect()
    }

    /// One of the reader's keys.
    pub fn key(&mut self, command: Command) -> Vec<Out> {
        let out = match command {
            Command::Other => return vec![Out::Hush],
            Command::Switch => return vec![Out::Switch],
            Command::Faster => return vec![Out::Rate(true)],
            Command::Slower => return vec![Out::Rate(false)],
            Command::Again => {
                let mut lines = self.last.iter().cloned();
                let first = lines.next().map(say);
                return first.into_iter().chain(lines.map(then)).collect();
            }
            Command::Next => self.step(1),
            Command::Previous => self.step(-1),
            Command::First => self.go(0, 1),
            Command::Last => self.go(self.nodes().len().wrapping_sub(1), -1),
            Command::Side(right) => self.side(right), // physical
            Command::Press => self.press(),
            Command::ReadOn => self.read_on(),
            Command::Where => self.place(),
            Command::Spell => self.spell(),
            Command::Help => self.help(),
        };
        self.out(out)
    }

    /// The next element with something to say in direction `by`.
    fn step(&mut self, by: isize) -> Vec<Out> {
        let next = match self.index(self.at) {
            Some(i) => i.checked_add_signed(by),
            None => Some(0),
        };
        match next {
            Some(i) => self.go(i, by),
            None => self.edge(by),
        }
    }

    /// The end of the elements in direction `by`: said, with the element it stays on.
    fn edge(&self, by: isize) -> Vec<Out> {
        let key = match (self.tree.is_some(), by > 0) {
            (false, _) => "reader.nothing",
            (true, true) => "reader.last",
            (true, false) => "reader.first",
        };
        vec![say(self.words.text(key))]
    }

    /// Stands on the first element with something to say from `from` in direction `by`.
    fn go(&mut self, from: usize, by: isize) -> Vec<Out> {
        let mut i = Some(from);
        while let Some(n) = i.and_then(|i| self.nodes().get(i)) {
            if self.words.says(n) {
                return self.stand(i.unwrap_or(from));
            }
            i = i.and_then(|i| i.checked_add_signed(by));
        }
        self.edge(by)
    }

    fn stand(&mut self, i: usize) -> Vec<Out> {
        let (Some(n), Some(tree)) = (self.nodes().get(i), self.tree.as_ref()) else {
            return Vec::new();
        };
        let (node, number, states) = (id(n), tree.tree, n.states);
        let mut out = vec![say(self.words.node(n))];
        let act = |act| Out::Act {
            tree: number,
            node,
            act,
        };
        // the keyboard's focus goes along, so that typing and Tab go on from here
        if states.has(TreeStates::FOCUSABLE) && !states.has(TreeStates::DISABLED) {
            if !states.has(TreeStates::FOCUSED) {
                self.led = Some(node);
                out.push(act(TreeAction::Focus));
            }
        } else if states.has(TreeStates::OFFSCREEN) {
            out.push(act(TreeAction::Show));
        }
        (self.at, self.letter) = (Some(node), 0);
        out
    }

    /// The text of the element the side keys walk through.
    fn letters(&self) -> Vec<char> {
        let Some(n) = self.here() else {
            return Vec::new();
        };
        let text = if n.value.is_empty() {
            &n.name
        } else {
            &n.value
        };
        text.chars().collect()
    }

    /// The character at the right or left of the one it stands on, as the eye sees the line.
    fn side(&mut self, right: bool) -> Vec<Out> {
        // physical
        let letters = self.letters();
        let strong = letters.iter().find(|c| c.is_alphabetic());
        let rtl = strong.is_some_and(|c| ('\u{0590}'..='\u{08FF}').contains(c));
        let next = if right != rtl {
            // physical
            self.letter + 1
        } else {
            self.letter.saturating_sub(1)
        };
        self.letter = next.min(letters.len());
        vec![say(self.words.letter(letters.get(self.letter).copied()))]
    }

    fn press(&mut self) -> Vec<Out> {
        let (Some(n), Some(tree)) = (self.here(), self.tree.as_ref()) else {
            return self.edge(1);
        };
        if n.states.has(TreeStates::DISABLED) {
            return vec![say(self.words.text("ui.state.disabled"))];
        }
        // there the press stays the person's own: the compositor only moves the focus
        let own = matches!(tree.window.kind, TreeSurface::Dialog | TreeSurface::Lock);
        let mut out = vec![Out::Act {
            tree: tree.tree,
            node: id(n),
            act: TreeAction::Press,
        }];
        if own {
            out.push(say(self.words.text("reader.press_yourself")));
        }
        out
    }

    fn read_on(&mut self) -> Vec<Out> {
        let from = self.index(self.at).unwrap_or(0);
        let lines = self.nodes().iter().skip(from).map(|n| self.words.node(n));
        let lines: Vec<String> = lines.filter(|l| !l.is_empty()).take(MAX_READ).collect();
        if lines.is_empty() {
            return self.edge(1);
        }
        let mut out: Vec<Out> = lines.into_iter().map(then).collect();
        out.insert(0, Out::Hush);
        out
    }

    fn place(&self) -> Vec<Out> {
        let Some(tree) = &self.tree else {
            return self.edge(1);
        };
        let node = self.here().map(|n| self.words.node(n));
        let mut out = vec![say(self.words.window(&tree.window))];
        out.extend(node.map(then));
        out
    }

    fn spell(&self) -> Vec<Out> {
        let letters = self.letters();
        let named = letters.iter().map(|c| self.words.letter(Some(*c)));
        vec![Out::Spell(named.collect())]
    }

    fn help(&self) -> Vec<Out> {
        let line = |n: usize| self.words.text(&format!("reader.help.{n}"));
        let mut out: Vec<Out> = (1..=HELP_LINES).map(line).map(then).collect();
        out.insert(0, Out::Hush);
        out
    }
}

/// Lines of the help (`reader.help.1` …).
pub const HELP_LINES: usize = 11;

fn same_surface(a: &TreeWindow, b: &TreeWindow) -> bool {
    (a.kind, a.window, &a.app_id) == (b.kind, b.window, &b.app_id)
}

/// The focused node: of a text an app draws itself the line with the caret (it follows its
/// owner).
fn focused(nodes: &[TreeNode]) -> Option<&TreeNode> {
    let mut all = nodes.iter().rev();
    all.find(|n| n.states.has(TreeStates::FOCUSED))
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
