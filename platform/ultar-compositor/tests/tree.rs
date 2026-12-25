//! The operating tree app → compositor → reader (OFFEN-PLAN 5.2a, 1.5, 1.9): no app reads
//! another one, the helper gets what is visible and nothing its picture shows black, the
//! screen reader follows the keys and never learns a password or a key that is not its own.

mod common;

use common::*;
use std::sync::mpsc::{channel, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::*;
use ultar_surface::ui::UiWindow;
use ultar_ui::widgets::{Button, Label, TextField};

const HELPER: u32 = 825;
const READER: u32 = 860;
const DIALOG: u32 = 815;
const LOCK: u32 = 814;
const APP: u32 = 20_001;
const OTHER: u32 = 20_002;

fn comp() -> Compositor {
    let rights = RightsTable::parse(
        "825 = \"ui.sight\"\n860 = \"ui.screen-reader\"\n815 = \"ui.system-dialog\"\n\
         814 = \"ui.lock-screen\"\n816 = \"ui.shell\"\n",
    );
    let config = Config {
        rights: rights.unwrap(),
        ..test_config()
    };
    compositor(config, &[(800, 600)])
}

/// An app that tells trees, with a window `color`.
fn app(comp: &mut Compositor, uid: u32, color: u32) -> Peer {
    let mut p = Peer::hello_as(comp, uid);
    p.send(&Request::Tree(TreeRequest::Tell));
    p.window(comp, 1, color);
    comp.render_now();
    p
}

fn node(id: u64, role: TreeRole, name: &str, rect: Rect) -> TreeNode {
    let mut n = TreeNode::new(id, role, rect);
    n.name = name.into();
    n
}

/// The number of the tree the compositor waits for, and whether it wants a change.
fn wanted(p: &mut Peer, comp: &mut Compositor) -> Option<(u32, bool)> {
    p.pump(comp);
    let mut found = None;
    p.events.retain(|e| match e {
        Event::Tree(TreeEvent::Wanted { tree, change, .. }) => {
            found = Some((*tree, *change));
            false
        }
        _ => true,
    });
    found
}

fn tell(p: &mut Peer, comp: &mut Compositor, tree: u32, nodes: Vec<TreeNode>) {
    p.send(&Request::Tree(TreeRequest::Nodes {
        surface: SurfaceId(1),
        tree,
        nodes,
        end: TreeEnd::Last,
    }));
    p.pump(comp);
}

/// What a reader got: whole trees and how looks ended.
#[derive(Default)]
struct Got {
    trees: Vec<WholeTree>,
    done: Vec<LookOutcome>,
    keys: Vec<(u16, u8)>,
}

fn got(p: &mut Peer, comp: &mut Compositor) -> Got {
    p.pump(comp);
    let (mut out, mut assembly) = (Got::default(), TreeAssembly::default());
    for e in p.take() {
        match e {
            Event::Tree(TreeEvent::Chunk(c)) => out.trees.extend(assembly.take(*c)),
            Event::Tree(TreeEvent::Done { outcome, .. }) => out.done.push(outcome),
            Event::Tree(TreeEvent::Key {
                code, modifiers, ..
            }) => out.keys.push((code, modifiers.0)),
            _ => {}
        }
    }
    out
}

fn look(p: &mut Peer, comp: &mut Compositor, at: LookAt) {
    p.send(&Request::Tree(TreeRequest::Look { ask: 7, at }));
    p.pump(comp);
}

fn names(tree: &WholeTree) -> Vec<&str> {
    tree.nodes.iter().map(|n| n.name.as_str()).collect()
}

fn whole_screen() -> LookAt {
    LookAt::Area {
        output: OutputId(0),
        rect: Rect::new(0, 0, 800, 600),
    }
}

#[test]
fn no_app_reads_another_one() {
    let mut comp = comp();
    let mut victim = app(&mut comp, APP, 0xff0000);
    for request in [
        TreeRequest::Look {
            ask: 1,
            at: whole_screen(),
        },
        TreeRequest::Watch {
            on: true,
            keys: Modifiers::default(),
        },
        TreeRequest::Act {
            tree: 1,
            node: 1,
            part: None,
            act: TreeAction::Press,
        },
    ] {
        let mut spy = Peer::hello_as(&mut comp, OTHER);
        spy.send(&Request::Tree(request));
        spy.pump(&mut comp);
        assert_eq!(spy.error(), Some(ErrorCode::Permission));
    }
    assert_eq!(wanted(&mut victim, &mut comp), None, "nobody asked it");
    // a tree nobody asked for goes nowhere and costs the app nothing
    let mut helper = Peer::hello_as(&mut comp, HELPER);
    tell(&mut victim, &mut comp, 1, Vec::new());
    assert!(victim.error().is_none());
    let got = got(&mut helper, &mut comp);
    assert!(got.trees.is_empty() && got.done.is_empty());
    // the helper is no screen reader and the other way round
    helper.send(&Request::Tree(TreeRequest::Watch {
        on: true,
        keys: Modifiers::default(),
    }));
    helper.pump(&mut comp);
    assert_eq!(helper.error(), Some(ErrorCode::Permission));
    let mut reader = Peer::hello_as(&mut comp, READER);
    look(&mut reader, &mut comp, LookAt::Front);
    assert_eq!(reader.error(), Some(ErrorCode::Permission));
}

#[test]
fn the_helper_gets_the_window_in_front_and_what_is_under_the_pointer() {
    let mut comp = comp();
    // the second window opens behind the first one, which keeps the keyboard
    let mut front = app(&mut comp, APP, 0xff0000);
    let mut behind = app(&mut comp, OTHER, 0x00ff00);
    let mut helper = Peer::hello_as(&mut comp, HELPER);
    let nodes = vec![
        node(1, TreeRole::Button, "Sichern", Rect::new(0, 0, 40, 10)),
        node(2, TreeRole::Button, "Abbrechen", Rect::new(100, 50, 20, 20)),
    ];
    look(&mut helper, &mut comp, LookAt::Front);
    assert_eq!(wanted(&mut behind, &mut comp), None, "not worked in");
    let (tree, change) = wanted(&mut front, &mut comp).unwrap();
    assert!(!change);
    tell(&mut front, &mut comp, tree, nodes);
    let seen = got(&mut helper, &mut comp);
    assert_eq!(seen.done, [LookOutcome::Seen]);
    assert_eq!(names(&seen.trees[0])[0], "Sichern");
    let window = &seen.trees[0].window;
    assert_eq!(window.kind, TreeSurface::Window);
    assert_eq!(window.window, comp.state.windows[1].id);
    assert!(comp.state.recording(), "the recording mark shows");

    // the corner of the other one that shows
    let content = comp.state.windows[0].content();
    let (x, y) = (content.max_x() - 5, content.max_y() - 5);
    move_to(&mut comp, f64::from(x), f64::from(y));
    look(&mut helper, &mut comp, LookAt::Pointer);
    let (tree, _) = wanted(&mut behind, &mut comp).unwrap();
    let corner = Rect::new(content.w - 10, content.h - 10, 10, 10);
    let nodes = vec![
        node(1, TreeRole::Button, "Sichern", corner),
        node(2, TreeRole::Button, "Abbrechen", Rect::new(0, 0, 40, 10)),
    ];
    tell(&mut behind, &mut comp, tree, nodes);
    let under = got(&mut helper, &mut comp);
    assert_eq!(names(&under.trees[0]), ["Sichern"]);
}

#[test]
fn the_first_window_of_a_wide_look_is_cut_to_what_shows() {
    let mut comp = comp();
    let mut below = app(&mut comp, APP, 0xff0000);
    person_asks(&mut comp);
    let _above = app(&mut comp, OTHER, 0x00ff00);
    let a = comp.state.windows[0].content();
    let mut helper = Peer::hello_as(&mut comp, HELPER);
    look(&mut helper, &mut comp, whole_screen());
    let mut secret = node(
        4,
        TreeRole::PasswordField,
        "Kennwort",
        Rect::new(0, 0, 4, 10),
    );
    secret.value = "geheim".into();
    let middle = Rect::new(a.w / 2 - 5, a.h / 2 - 5, 10, 10);
    let mut away = node(3, TreeRole::Text, "scrolled away", Rect::new(0, 0, 4, 10));
    away.states = TreeStates(TreeStates::OFFSCREEN);
    let nodes = vec![
        node(1, TreeRole::Text, "seen", Rect::new(0, 0, 4, 10)),
        node(2, TreeRole::Text, "covered", middle),
        away,
        secret,
        node(5, TreeRole::Text, "outside", Rect::new(5000, 0, 10, 10)),
    ];
    let (tree, _) = wanted(&mut below, &mut comp).unwrap();
    tell(&mut below, &mut comp, tree, nodes);
    let got = got(&mut helper, &mut comp);
    assert_eq!(names(&got.trees[0]), ["seen", "Kennwort"]);
    assert_eq!(got.trees[0].nodes[1].value, "", "never a password");
}

#[test]
fn what_the_picture_shows_black_is_not_told() {
    let mut comp = comp();
    let mut p = app(&mut comp, APP, 0xff0000);
    let mut helper = Peer::hello_as(&mut comp, HELPER);
    let field = |p: &mut Peer, comp: &mut Compositor, enabled| {
        p.send(&Request::TextInput {
            surface: SurfaceId(1),
            enabled,
            purpose: 2,
        });
        p.pump(comp);
    };
    // a password is typed in the window
    field(&mut p, &mut comp, true);
    for at in [LookAt::Front, whole_screen()] {
        look(&mut helper, &mut comp, at);
        assert_eq!(wanted(&mut p, &mut comp), None);
        assert_eq!(got(&mut helper, &mut comp).done, [LookOutcome::Hidden]);
    }
    field(&mut p, &mut comp, false);
    // the field opens after the question: the answer is dropped
    look(&mut helper, &mut comp, LookAt::Front);
    let (tree, _) = wanted(&mut p, &mut comp).unwrap();
    field(&mut p, &mut comp, true);
    let rect = Rect::new(0, 0, 40, 10);
    tell(
        &mut p,
        &mut comp,
        tree,
        vec![node(1, TreeRole::Text, "x", rect)],
    );
    let late = got(&mut helper, &mut comp);
    assert!(late.trees.is_empty());
    assert_eq!(late.done, [LookOutcome::Hidden]);
    field(&mut p, &mut comp, false);
    // a system dialog is open
    let mut dialog = Peer::hello_as(&mut comp, DIALOG);
    dialog.send(&Request::Tree(TreeRequest::Tell));
    dialog.window_role(&mut comp, 1, Role::SystemDialog, 0xffffff);
    comp.render_now();
    look(&mut helper, &mut comp, LookAt::Front);
    assert_eq!(got(&mut helper, &mut comp).done, [LookOutcome::Hidden]);
    let middle = LookAt::Point {
        output: OutputId(0),
        x: 400,
        y: 300,
    };
    look(&mut helper, &mut comp, middle);
    assert_eq!(got(&mut helper, &mut comp).done, [LookOutcome::Hidden]);
    assert_eq!(wanted(&mut dialog, &mut comp), None);
    // the session is locked
    drop(dialog);
    let mut lock = Peer::hello_as(&mut comp, LOCK);
    lock.pump(&mut comp);
    assert!(comp.state.lock());
    look(&mut helper, &mut comp, whole_screen());
    assert_eq!(got(&mut helper, &mut comp).done, [LookOutcome::Hidden]);
    assert_eq!(wanted(&mut p, &mut comp), None);
}

#[test]
fn an_app_without_a_tree_or_without_an_answer_does_not_hold_the_look() {
    let mut comp = comp();
    let mut foreign = Peer::hello_as(&mut comp, APP);
    foreign.window(&mut comp, 1, 0xff0000);
    comp.render_now();
    let mut helper = Peer::hello_as(&mut comp, HELPER);
    look(&mut helper, &mut comp, LookAt::Front);
    let none = got(&mut helper, &mut comp);
    assert!(!none.trees[0].told);
    assert_eq!(none.done, [LookOutcome::Seen]);
    drop(foreign);
    let mut silent = app(&mut comp, OTHER, 0x00ff00);
    look(&mut helper, &mut comp, LookAt::Front);
    assert!(wanted(&mut silent, &mut comp).is_some());
    assert!(got(&mut helper, &mut comp).done.is_empty());
    std::thread::sleep(Duration::from_millis(
        ultar_compositor::state::ANSWER_MS + 20,
    ));
    let late = got(&mut helper, &mut comp);
    assert!(!late.trees[0].told);
    assert_eq!(late.done, [LookOutcome::Seen]);
}

fn watch(p: &mut Peer, comp: &mut Compositor, keys: u8) {
    p.send(&Request::Tree(TreeRequest::Watch {
        on: true,
        keys: Modifiers(keys),
    }));
    p.pump(comp);
}

/// A tree of one button.
fn button(id: u64, name: &str) -> Vec<TreeNode> {
    vec![node(id, TreeRole::Button, name, Rect::new(0, 0, 40, 10))]
}

/// The reader presses `node` of `tree`.
fn act(reader: &mut Peer, comp: &mut Compositor, tree: u32, node: u64) {
    reader.send(&Request::Tree(TreeRequest::Act {
        tree,
        node,
        part: None,
        act: TreeAction::Press,
    }));
    reader.pump(comp);
}

/// What `p` was told to do last.
fn acted(p: &mut Peer) -> Option<(u64, TreeAction)> {
    p.take().into_iter().find_map(|e| match e {
        Event::Tree(TreeEvent::Act { node, act, .. }) => Some((node, act)),
        _ => None,
    })
}

#[test]
fn the_screen_reader_follows_the_keys_and_every_change() {
    let mut comp = comp();
    let mut p = app(&mut comp, APP, 0xff0000);
    let mut reader = Peer::hello_as(&mut comp, READER);
    watch(&mut reader, &mut comp, 0);
    let (first, change) = wanted(&mut p, &mut comp).unwrap();
    assert!(!change, "at once");
    tell(&mut p, &mut comp, first, button(1, "Sichern"));
    let one = got(&mut reader, &mut comp);
    assert_eq!(names(&one.trees[0]), ["Sichern"]);
    assert_eq!((one.trees[0].ask, one.trees[0].tree), (0, first));
    // the next one is wanted after a pause, and only when it changed
    std::thread::sleep(Duration::from_millis(
        ultar_compositor::state::READER_MS + 10,
    ));
    let (second, change) = wanted(&mut p, &mut comp).unwrap();
    assert!(change && second > first);
    std::thread::sleep(Duration::from_millis(
        ultar_compositor::state::READER_MS + 10,
    ));
    assert_eq!(wanted(&mut p, &mut comp), None, "one question at a time");
    assert_eq!(
        comp.state.next_deadline(),
        None,
        "an idle screen costs nothing"
    );

    // a system dialog takes the keys: the reader is there too, but the press is the person's
    let mut dialog = Peer::hello_as(&mut comp, DIALOG);
    dialog.send(&Request::Tree(TreeRequest::Tell));
    dialog.window_role(&mut comp, 1, Role::SystemDialog, 0xffffff);
    let (tree, _) = wanted(&mut dialog, &mut comp).unwrap();
    tell(&mut dialog, &mut comp, tree, button(9, "Erlauben"));
    let there = got(&mut reader, &mut comp);
    assert_eq!(there.trees[0].window.kind, TreeSurface::Dialog);
    act(&mut reader, &mut comp, tree, 9);
    dialog.pump(&mut comp);
    assert_eq!(acted(&mut dialog), Some((9, TreeAction::Focus)));
    // a node of the window that had the keys before is not under the cursor any more
    act(&mut reader, &mut comp, first, 1);
    p.pump(&mut comp);
    assert_eq!(acted(&mut p), None);
    drop(dialog);
    let (tree, change) = wanted(&mut p, &mut comp).unwrap();
    assert!(!change, "back to the window at once");
    tell(&mut p, &mut comp, tree, button(1, "Sichern"));
    act(&mut reader, &mut comp, tree, 1);
    p.pump(&mut comp);
    assert_eq!(acted(&mut p), Some((1, TreeAction::Press)));
}

#[test]
fn keys_of_the_screen_reader_are_its_own_and_others_stay_unnamed() {
    let mut comp = comp();
    let mut p = app(&mut comp, APP, 0xff0000);
    let mut reader = Peer::hello_as(&mut comp, READER);
    let chord = |comp: &mut Compositor, held: &[u16], code: u16| {
        held.iter().for_each(|&k| key(comp, k, true));
        key(comp, code, true);
        key(comp, code, false);
        held.iter().rev().for_each(|&k| key(comp, k, false));
    };
    let (ctrl, alt, sup, s, down) = (29, 56, 125, 31, 108);
    // off: only the switch reaches it
    chord(&mut comp, &[ctrl, alt], down);
    chord(&mut comp, &[sup, alt], s);
    let off = got(&mut reader, &mut comp);
    let switch = (s, Modifiers::SUPER | Modifiers::ALT);
    assert_eq!(off.keys, [switch]);
    p.pump(&mut comp);
    let codes = |p: &mut Peer| {
        let keys = p.take().into_iter().filter_map(|e| match e {
            Event::Key { code, state: 1, .. } => Some(code),
            _ => None,
        });
        keys.collect::<Vec<u16>>()
    };
    assert_eq!(codes(&mut p), [ctrl, alt, down, sup, alt]);
    // on: its chord is its own, a letter is only "some key"
    watch(&mut reader, &mut comp, Modifiers::CTRL | Modifiers::ALT);
    chord(&mut comp, &[ctrl, alt], down);
    chord(&mut comp, &[], 30);
    let on = got(&mut reader, &mut comp);
    let own = (down, Modifiers::CTRL | Modifiers::ALT);
    assert_eq!(on.keys, [(0, 0), (0, 0), own, (0, 0)]);
    p.pump(&mut comp);
    assert_eq!(codes(&mut p), [ctrl, alt, 30]);
    // the secure attention key locks, whoever claims Ctrl+Alt
    let mut lock = Peer::hello_as(&mut comp, LOCK);
    lock.pump(&mut comp);
    chord(&mut comp, &[ctrl, alt], 111);
    assert!(comp.state.locked());
    let keys = got(&mut reader, &mut comp).keys;
    assert!(keys.iter().all(|(code, _)| *code != 111));
    // the switch works on the lock screen
    chord(&mut comp, &[sup, alt], s);
    assert!(got(&mut reader, &mut comp).keys.contains(&switch));
}

/// A window with a password field and a button in a thread of its own; the button renames
/// itself when it is pressed and says so. A while later the program renames it once more and
/// paints that itself, as the apps do with what their services tell them.
fn toolkit_window(path: std::path::PathBuf, pressed: Sender<()>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let env = ultar_ui::paint::PaintEnv::new(ultar_ui::Lang::Ar, Default::default());
        let tr = ultar_i18n::Translator::empty(ultar_ui::Lang::Ar);
        let mode = ultar_ui::tokens::InputMode::Pointer;
        let size = ultar_ui::Size::new(400.0, 300.0);
        let mut ui = ultar_ui::ui::Ui::new(env, mode, size, tr).unwrap();
        let root = ui.root();
        let secret = TextField::password(Label::data("Kennwort")).text("geheim-4711");
        ui.add(root, secret).unwrap();
        let save = ui.add(root, Button::new(Label::data("Sichern"))).unwrap();
        let client = Client::connect(&path, "org.ultar.test").unwrap();
        let mut win = UiWindow::new(client, &WindowConfig::toplevel("ملاحظات"), ui).unwrap();
        let mut later = None;
        while let Ok(actions) = win.dispatch(Some(Duration::from_millis(20))) {
            if actions.iter().any(|a| a.node == save) {
                let renamed = Label::data("Gesichert");
                win.ui_mut().set_label(save, renamed).unwrap();
                let _ = pressed.send(());
                later = Some(Instant::now() + Duration::from_millis(500));
            }
            if later.is_some_and(|at| Instant::now() >= at) {
                later = None;
                let renamed = Label::data("Von selbst");
                win.ui_mut().set_label(save, renamed).unwrap();
                // (the compositor may be gone: the reader has heard it by now)
                let _ = win.draw();
            }
        }
    })
}

/// The next whole tree with a node called `name`.
fn tree_with(comp: &mut Compositor, reader: &mut Peer, name: &str) -> WholeTree {
    let mut assembly = TreeAssembly::default();
    for _ in 0..500 {
        comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        reader.pump(comp);
        for e in reader.take() {
            let Event::Tree(TreeEvent::Chunk(c)) = e else {
                continue;
            };
            let there = |t: &WholeTree| t.nodes.iter().any(|n| n.name == name);
            if let Some(tree) = assembly.take(*c).filter(there) {
                return tree;
            }
        }
    }
    panic!("no tree with {name}");
}

/// The tree of a real window of the toolkit reaches the reader, a press of the reader reaches
/// its button, and the change comes back.
#[test]
fn a_window_of_the_toolkit_is_read_and_operated() {
    let mut comp = comp();
    let dir = temp_dir("tree");
    let path = listen(&mut comp, &dir);
    let (tx, pressed) = channel();
    let window = toolkit_window(path, tx);
    let mut reader = Peer::hello_as(&mut comp, READER);
    watch(&mut reader, &mut comp, 0);
    let tree = tree_with(&mut comp, &mut reader, "Sichern");
    assert_eq!(tree.window.title, "ملاحظات");
    let mut nodes = tree.nodes.iter();
    let field = nodes.find(|n| n.role == TreeRole::PasswordField).unwrap();
    assert_eq!(field.value, "");
    let button = tree.nodes.iter().find(|n| n.name == "Sichern").unwrap();
    assert_eq!(button.role, TreeRole::Button);
    reader.send(&Request::Tree(TreeRequest::Act {
        tree: tree.tree,
        node: button.node,
        part: button.part,
        act: TreeAction::Press,
    }));
    let changed = tree_with(&mut comp, &mut reader, "Gesichert");
    assert!(pressed.recv_timeout(Duration::from_secs(5)).is_ok());
    assert!(changed.tree > tree.tree);
    tree_with(&mut comp, &mut reader, "Von selbst");
    drop(comp);
    window.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
