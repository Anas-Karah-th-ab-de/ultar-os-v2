//! What the reader says, with trees made by hand.

use super::*;
use ultar_surface::proto::{OutputId, Rect};

fn window(kind: TreeSurface, title: &str) -> TreeWindow {
    TreeWindow {
        window: 7,
        kind,
        app_id: "org.ultar.test".into(),
        title: title.into(),
        area: Rect::default(),
        output: OutputId(0),
        scale_milli: 1000,
    }
}

fn node(id: u64, role: TreeRole, name: &str) -> TreeNode {
    let mut n = TreeNode::new(id, role, Rect::default());
    n.name = name.into();
    n
}

fn with(mut n: TreeNode, states: u32) -> TreeNode {
    n.states = TreeStates(n.states.0 | states);
    n
}

fn tree(number: u32, title: &str, nodes: Vec<TreeNode>) -> WholeTree {
    WholeTree {
        ask: 0,
        tree: number,
        window: window(TreeSurface::Window, title),
        nodes,
        told: true,
    }
}

const FOCUS: u32 = TreeStates::FOCUSED | TreeStates::FOCUSABLE;
const CAN: u32 = TreeStates::FOCUSABLE;

/// A small form; the focus stands on node `focus`.
fn form(number: u32, focus: u64) -> WholeTree {
    let nodes = vec![
        node(1, TreeRole::Group, ""),
        node(2, TreeRole::Text, "Your name"),
        with(node(3, TreeRole::TextField, "Name"), CAN),
        with(
            node(4, TreeRole::Switch, "Remember"),
            CAN | TreeStates::UNCHECKED,
        ),
        with(node(5, TreeRole::Button, "Save"), CAN),
    ];
    let at = |n: TreeNode| match n.node == focus {
        true => with(n, FOCUS),
        false => n,
    };
    tree(number, "Form", nodes.into_iter().map(at).collect())
}

fn lines(out: &[Out]) -> Vec<String> {
    let line = |o: &Out| match o {
        Out::Say { line, .. } => Some(line.clone()),
        _ => None,
    };
    out.iter().filter_map(line).collect()
}

#[test]
fn a_new_window_says_its_title_and_the_focus_then_only_what_changes() {
    let mut r = Reader::new(Lang::En);
    let out = r.tree(form(1, 3));
    assert_eq!(lines(&out), ["Form, window", "Name, text field, empty"]);
    assert!(matches!(&out[0], Out::Say { stop: true, .. }));
    assert!(matches!(&out[1], Out::Say { stop: false, .. }));
    assert!(r.tree(form(2, 3)).is_empty(), "nothing changed");
    // Tab goes on
    let out = r.tree(form(3, 4));
    assert_eq!(lines(&out), ["Remember, switch, off"]);
    // the switch is turned: only its state
    let mut turned = form(4, 4);
    turned.nodes[3].states = TreeStates(FOCUS | TreeStates::CHECKED);
    assert_eq!(lines(&r.tree(turned)), ["on"]);
    // another window
    let mut other = form(5, 5);
    (other.window.window, other.window.title) = (8, "Other".into());
    assert_eq!(lines(&r.tree(other)), ["Other, window", "Save, button"]);
}

#[test]
fn the_german_and_arabic_words_are_used() {
    let mut r = Reader::new(Lang::De);
    assert!(lines(&r.tree(form(1, 5)))[0].ends_with("Fenster"));
    let mut r = Reader::new(Lang::Ar);
    assert!(lines(&r.tree(form(1, 5)))[0].ends_with("نافذة"));
}

fn typed(number: u32, value: &str, caret: u32) -> WholeTree {
    let mut t = form(number, 3);
    t.nodes[2].value = value.into();
    t.nodes[2].caret = Some((caret, caret));
    t
}

#[test]
fn typing_is_echoed_and_a_password_never() {
    let mut r = Reader::new(Lang::En);
    r.tree(typed(1, "", 0));
    assert_eq!(lines(&r.tree(typed(2, "h", 1))), ["h"]);
    assert_eq!(lines(&r.tree(typed(3, "hi", 2))), ["i"]);
    assert_eq!(lines(&r.tree(typed(4, "hi ", 3))), ["hi"]);
    assert_eq!(lines(&r.tree(typed(5, "hi", 2))), ["space deleted"]);
    assert_eq!(lines(&r.tree(typed(6, "hi", 0))), ["h"]);
    let secret = |n: u32| {
        let mut t = form(n, 3);
        t.nodes[2].role = TreeRole::PasswordField;
        t
    };
    let mut r = Reader::new(Lang::En);
    assert_eq!(lines(&r.tree(secret(1)))[1], "Name, password field");
    assert!(r.tree(secret(2)).is_empty());
}

#[test]
fn a_dialog_says_its_words_before_the_focus_and_a_message_comes_after() {
    let mut r = Reader::new(Lang::En);
    let mut ask = form(1, 5);
    ask.window.kind = TreeSurface::Dialog;
    let out = r.tree(ask);
    assert_eq!(
        lines(&out),
        ["question of the system", "Your name", "Save, button"]
    );
    // a dialog inside a window
    let mut r = Reader::new(Lang::En);
    r.tree(form(1, 5));
    let mut open = form(2, 11);
    open.nodes.push(node(9, TreeRole::AlertDialog, "Delete?"));
    open.nodes
        .push(node(10, TreeRole::Text, "It cannot be undone."));
    open.nodes
        .push(with(node(11, TreeRole::Button, "Cancel"), FOCUS));
    let said = lines(&r.tree(open));
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[0].starts_with("Delete?"));
    assert_eq!(said[1..], ["It cannot be undone.", "Cancel, button"]);
    // "Saved" appears
    let mut r = Reader::new(Lang::En);
    r.tree(form(1, 5));
    let mut saved = form(2, 5);
    saved.nodes.push(node(12, TreeRole::Status, "Saved"));
    assert_eq!(lines(&r.tree(saved.clone())), ["Saved"]);
    saved.tree = 3;
    assert!(r.tree(saved).is_empty(), "once");
}

fn acts(out: &[Out]) -> Vec<(u64, TreeAction)> {
    let act = |o: &Out| match o {
        Out::Act { node, act, .. } => Some((node.0, *act)),
        _ => None,
    };
    out.iter().filter_map(act).collect()
}

#[test]
fn the_keys_walk_in_reading_order_and_the_focus_goes_along() {
    let mut r = Reader::new(Lang::En);
    r.tree(form(1, 3));
    let out = r.key(Command::Next);
    assert_eq!(lines(&out), ["Remember, switch, off"]);
    assert_eq!(acts(&out), [(4, TreeAction::Focus)]);
    // the focus arrives there: it was said already
    assert!(r.tree(form(2, 4)).is_empty());
    assert_eq!(lines(&r.key(Command::Next)), ["Save, button"]);
    r.tree(form(3, 5));
    assert_eq!(lines(&r.key(Command::Next)), ["End"]);
    // back over the group without a name, onto a text (no focus there)
    let out = r.key(Command::First);
    assert_eq!(
        (lines(&out), acts(&out)),
        (vec!["Your name".into()], vec![])
    );
    assert_eq!(lines(&r.key(Command::Previous)), ["Beginning"]);
    assert_eq!(lines(&r.key(Command::Last)), ["Save, button"]);
    let press = r.key(Command::Press);
    assert_eq!(acts(&press), [(5, TreeAction::Press)]);
    // what is out of sight is brought into it
    let mut far = form(4, 5);
    far.nodes[1] = with(node(2, TreeRole::Text, "Your name"), TreeStates::OFFSCREEN);
    r.tree(far);
    assert_eq!(acts(&r.key(Command::First)), [(2, TreeAction::Show)]);
}

#[test]
fn in_a_question_of_the_system_only_the_person_presses() {
    let mut r = Reader::new(Lang::En);
    let mut ask = form(1, 5);
    ask.window.kind = TreeSurface::Dialog;
    r.tree(ask);
    let said = lines(&r.key(Command::Press));
    assert!(said[0].contains("press the Enter key"), "{said:?}");
    let mut off = form(1, 5);
    off.nodes[4].states = TreeStates(FOCUS | TreeStates::DISABLED);
    let mut r = Reader::new(Lang::En);
    r.tree(off);
    let out = r.key(Command::Press);
    assert_eq!((acts(&out).len(), lines(&out).len()), (0, 1));
}

#[test]
fn letters_read_on_again_where_and_help() {
    let mut r = Reader::new(Lang::En);
    r.tree(typed(1, "ab", 0));
    assert_eq!(lines(&r.key(Command::Side(true))), ["b"]);
    assert_eq!(lines(&r.key(Command::Side(true))), ["end of text"]);
    assert_eq!(lines(&r.key(Command::Side(false))), ["b"]);
    let spelled = r.key(Command::Spell);
    assert_eq!(spelled, [Out::Spell(vec!["a".into(), "b".into()])]);
    let read = r.key(Command::ReadOn);
    assert_eq!(read[0], Out::Hush);
    assert_eq!(lines(&read).len(), 3, "from the field to the end");
    assert_eq!(lines(&r.key(Command::Again)).len(), 3);
    let place = lines(&r.key(Command::Where));
    assert_eq!(place[0], "Form, window");
    assert_eq!(lines(&r.key(Command::Help)).len(), HELP_LINES);
    assert_eq!(r.key(Command::Other), [Out::Hush]);
    // an Arabic word: its next letter is at the left
    let mut r = Reader::new(Lang::Ar);
    r.tree(typed(1, "باب", 0));
    assert_eq!(lines(&r.key(Command::Side(false))), ["ا"]);
}

#[test]
fn an_app_without_a_tree_says_so_and_nothing_open_too() {
    let mut r = Reader::new(Lang::En);
    let mut mute = tree(1, "Rechnung.exe", Vec::new());
    mute.told = false;
    let said = lines(&r.tree(mute));
    assert_eq!(said[0], "Rechnung.exe, window");
    assert!(said[1].contains("cannot be read"));
    r.nothing();
    assert_eq!(lines(&r.key(Command::Where)), ["Nothing is open"]);
}

#[test]
fn a_drawn_text_says_the_line_the_caret_came_to() {
    let page = |n: u32, line: u32| {
        let mut nodes = vec![with(node(1, TreeRole::Document, "note.txt"), FOCUS)];
        for i in 0..3u32 {
            let mut l = node(1, TreeRole::Text, &format!("line {i}"));
            l.part = Some(i);
            if i == line {
                l = with(l, FOCUS);
            }
            nodes.push(l);
        }
        tree(n, "Editor", nodes)
    };
    let mut r = Reader::new(Lang::En);
    assert_eq!(lines(&r.tree(page(1, 0))), ["Editor, window", "line 0"]);
    assert_eq!(lines(&r.tree(page(2, 2))), ["line 2"]);
}
