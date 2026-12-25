//! The bytes of the operating tree: every message, passwords, odd texts, parts.

use super::super::{Event, Request};
use super::*;
use crate::wire::HEADER;

fn node(role: TreeRole) -> TreeNode {
    let mut n = TreeNode::new(7 << 16 | 3, role, Rect::new(-4, 8, 120, 40));
    n.name = "حفظ".into();
    n.value = "ملاحظات\nسطر".into();
    n.description = "يحفظ الملف".into();
    n.error = "لا مكان".into();
    n.label = "الاسم".into();
    n.part = Some(1 << 24);
    n.states = TreeStates(TreeStates::FOCUSED | TreeStates::OFFSCREEN);
    n.level = 2;
    n.position = (2, 3);
    n.caret = Some((1, 4));
    n
}

fn requests() -> Vec<TreeRequest> {
    vec![
        TreeRequest::Nodes {
            surface: SurfaceId(4),
            tree: 9,
            nodes: vec![node(TreeRole::Button), node(TreeRole::Document)],
            end: TreeEnd::More,
        },
        TreeRequest::Nodes {
            surface: SurfaceId(4),
            tree: 9,
            nodes: Vec::new(),
            end: TreeEnd::NoTree,
        },
        TreeRequest::Look {
            ask: 1,
            at: LookAt::Front,
        },
        TreeRequest::Look {
            ask: 2,
            at: LookAt::Pointer,
        },
        TreeRequest::Look {
            ask: 3,
            at: LookAt::Point {
                output: OutputId(1),
                x: 5,
                y: 6,
            },
        },
        TreeRequest::Look {
            ask: 4,
            at: LookAt::Area {
                output: OutputId(1),
                rect: Rect::new(1, 2, 3, 4),
            },
        },
        TreeRequest::Watch {
            on: true,
            keys: Modifiers(Modifiers::CTRL | Modifiers::ALT),
        },
        TreeRequest::Act {
            tree: 9,
            node: 1 << 40,
            part: None,
            act: TreeAction::Show,
        },
        TreeRequest::Tell,
    ]
}

fn events() -> Vec<TreeEvent> {
    let window = TreeWindow {
        window: 3,
        kind: TreeSurface::Notice,
        app_id: "org.ultar.editor".into(),
        title: "ملاحظات.txt".into(),
        area: Rect::new(10, 20, 640, 480),
        output: OutputId(1),
        scale_milli: 1250,
    };
    vec![
        TreeEvent::Wanted {
            surface: SurfaceId(4),
            tree: 9,
            change: true,
        },
        TreeEvent::Chunk(Box::new(TreeChunk {
            ask: 0,
            tree: 9,
            window,
            nodes: vec![node(TreeRole::Cell)],
            end: TreeEnd::Last,
        })),
        TreeEvent::Done {
            ask: 3,
            outcome: LookOutcome::Nothing,
        },
        TreeEvent::Act {
            surface: SurfaceId(4),
            node: 5,
            part: Some(2),
            act: TreeAction::Press,
            serial: 77,
        },
        TreeEvent::Key {
            code: 105,
            modifiers: Modifiers(Modifiers::CTRL | Modifiers::ALT),
            serial: 78,
        },
    ]
}

#[test]
fn every_message_travels_and_a_cut_one_is_refused() {
    for request in requests() {
        let request = Request::Tree(request);
        let frame = request.encode().unwrap();
        let (op, body) = (request.opcode(), &frame[HEADER..]);
        assert!((FIRST_REQUEST..=LAST_REQUEST).contains(&op));
        assert_eq!(Request::decode(op, body).unwrap(), request);
        for cut in 0..body.len() {
            assert!(Request::decode(op, &body[..cut]).is_err(), "{request:?}");
        }
    }
    for event in events() {
        let event = Event::Tree(event);
        let frame = event.encode().unwrap();
        let (op, body) = (event.opcode(), &frame[HEADER..]);
        assert!((FIRST_EVENT..=LAST_EVENT).contains(&op));
        assert_eq!(Event::decode(op, body).unwrap(), event);
        for cut in 0..body.len() {
            assert!(Event::decode(op, &body[..cut]).is_err(), "{event:?}");
        }
    }
}

#[test]
fn a_password_never_gets_onto_the_wire_nor_out_of_it() {
    let mut field = node(TreeRole::PasswordField);
    field.value = "geheim-4711".into();
    let request = Request::Tree(TreeRequest::Nodes {
        surface: SurfaceId(1),
        tree: 1,
        nodes: vec![field.clone()],
        end: TreeEnd::Last,
    });
    let frame = request.encode().unwrap();
    assert!(!frame.windows(6).any(|w| w == b"geheim"));
    // an app that writes the bytes itself: the decoder drops the value
    let mut open = field;
    open.role = TreeRole::TextField;
    let mut w = Writer::new(72);
    w.u32(1).u32(1).u8(1).u16(1);
    encode_node(&open, &mut w);
    let mut frame = w.finish().unwrap();
    // u32 surface, u32 tree, u8 end, u16 count, u64 node, u8 flags, u32 part, then the role
    let at = HEADER + 4 + 4 + 1 + 2 + 8 + 1 + 4;
    let role = |r: TreeRole| TreeRole::ALL.iter().position(|x| *x == r).unwrap() as u8;
    assert_eq!(frame[at], role(TreeRole::TextField));
    frame[at] = role(TreeRole::PasswordField);
    let Request::Tree(TreeRequest::Nodes { nodes, .. }) =
        Request::decode(72, &frame[HEADER..]).unwrap()
    else {
        panic!("another request");
    };
    assert_eq!((nodes[0].value.as_str(), nodes[0].caret), ("", None));
}

#[test]
fn odd_characters_and_long_texts_do_not_end_the_app() {
    let mut n = TreeNode::new(1, TreeRole::Text, Rect::default());
    n.name = format!("a\u{7}b\r\n{}", "ش".repeat(4000));
    let request = Request::Tree(TreeRequest::Nodes {
        surface: SurfaceId(1),
        tree: 1,
        nodes: vec![n; MAX_TREE_PART + 9],
        end: TreeEnd::Last,
    });
    let frame = request.encode().unwrap();
    let Request::Tree(TreeRequest::Nodes { nodes, .. }) =
        Request::decode(72, &frame[HEADER..]).unwrap()
    else {
        panic!("another request");
    };
    assert_eq!(nodes.len(), MAX_TREE_PART);
    assert!(nodes[0].name.starts_with("a b \nش"));
    assert!(nodes[0].name.len() <= MAX_TREE_TEXT);
}

#[test]
fn a_tree_travels_in_parts_and_comes_together_again() {
    let many: Vec<TreeNode> = (0..MAX_TREE_NODES as u64 + 50)
        .map(|i| TreeNode::new(i, TreeRole::Text, Rect::default()))
        .collect();
    let parts = tree_parts(many.clone());
    assert_eq!(parts.len(), MAX_TREE_NODES.div_ceil(MAX_TREE_PART));
    let window = TreeWindow {
        window: 1,
        kind: TreeSurface::Window,
        app_id: String::new(),
        title: String::new(),
        area: Rect::default(),
        output: OutputId(0),
        scale_milli: 1000,
    };
    let chunk = |tree, nodes, end| TreeChunk {
        ask: 0,
        tree,
        window: window.clone(),
        nodes,
        end,
    };
    let mut assembly = TreeAssembly::default();
    // half of an older tree never gets into the next one
    let old = vec![TreeNode::new(9999, TreeRole::Text, Rect::default())];
    assert!(assembly.take(chunk(1, old, TreeEnd::More)).is_none());
    let mut whole = None;
    for (nodes, end) in parts {
        assert!(whole.is_none());
        whole = assembly.take(chunk(2, nodes, end));
    }
    assert_eq!(whole.unwrap().nodes, many[..MAX_TREE_NODES]);
    let long = |i| {
        let mut n = TreeNode::new(i, TreeRole::Text, Rect::default());
        n.value = "x".repeat(MAX_TREE_VALUE);
        n
    };
    for (nodes, _) in tree_parts((0..200).map(long).collect()) {
        let bytes: usize = nodes.iter().map(TreeNode::text_bytes).sum();
        assert!(!nodes.is_empty() && bytes <= MAX_TREE_PART_BYTES);
    }
    assert_eq!(tree_parts(Vec::new()), vec![(Vec::new(), TreeEnd::Last)]);
    let none = assembly
        .take(chunk(3, Vec::new(), TreeEnd::NoTree))
        .unwrap();
    assert!(!none.told);
}

#[test]
fn the_states_are_spoken_by_their_role() {
    let mut n = TreeNode::new(1, TreeRole::Switch, Rect::default());
    n.states = TreeStates::default()
        .with(TreeStates::CHECKED, true)
        .with(TreeStates::DISABLED, true)
        .with(TreeStates::BUSY, false);
    assert_eq!(n.state_keys(), ["ui.state.on", "ui.state.disabled"]);
    n.role = TreeRole::Checkbox;
    assert_eq!(n.state_keys(), ["ui.state.checked", "ui.state.disabled"]);
    assert_eq!(TreeRole::TextField.name_key(), "ui.role.text_field");
    assert_eq!(TreeRole::Cell.word(), "cell");
}
