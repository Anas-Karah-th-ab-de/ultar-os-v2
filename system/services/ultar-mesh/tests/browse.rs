//! A paired device as a place in Files (OFFEN-PLAN 9.6c, B34): the read contract between two
//! devices – what is shared is listed, one shared file is fetched and taken without a question,
//! and nothing reaches a device that is not paired or a file nobody asked for.
mod common;

use common::World;
use ultar_bus::messages::launcher::{ItemKind, Listed};
use ultar_bus::messages::mesh::{DeviceKind, SendOutcome};
use ultar_mesh::node::Effect;

const PHONE: (DeviceKind, &[&str]) = (DeviceKind::Phone, &[]);
const PC: (DeviceKind, &[&str]) = (DeviceKind::Desktop, &[]);

fn meshed(tag: &str) -> World {
    let mut w = World::new(tag, &[PHONE, PC, PC]);
    w.link(0, 1);
    w.pair(0, 1, None);
    // device 2 is connected but not paired
    w.link(0, 2);
    for i in 0..3 {
        w.take(i);
    }
    w
}

fn listed(name: &str, kind: ItemKind) -> Listed {
    Listed {
        name: name.into(),
        kind,
        size: 3,
        modified: 0,
    }
}

#[test]
fn a_paired_device_lists_what_it_shares_and_nobody_else_is_asked() {
    let mut w = meshed("browse-list");
    let (pc, phone, stranger) = (w.id(1), w.id(0), w.id(2));
    assert!(w.nodes[0].browse(&stranger, &[]).is_none(), "not paired");
    assert!(w.nodes[0].browse(&pc, &[".ssh".into()]).is_none(), "hidden");
    let (id, effects) = w.nodes[0].browse(&pc, &["Fotos".into()]).unwrap();
    w.run(0, effects);
    let asked = w.take(1);
    assert_eq!(
        asked,
        [Effect::BrowseServe {
            peer: phone.clone(),
            id,
            path: vec!["Fotos".into()]
        }]
    );
    // the launcher there answered: one picture
    let items = vec![listed("a.png", ItemKind::File)];
    let effects = w.nodes[1].browse_reply(&phone, id, Some(items.clone()));
    w.run(1, effects);
    assert_eq!(
        w.take(0),
        [Effect::Browsed {
            id,
            ok: true,
            items
        }]
    );
    // nothing shared there: "no"
    let (id, effects) = w.nodes[0].browse(&pc, &["Privat".into()]).unwrap();
    w.run(0, effects);
    w.take(1);
    let effects = w.nodes[1].browse_reply(&phone, id, None);
    w.run(1, effects);
    assert_eq!(
        w.take(0),
        [Effect::Browsed {
            id,
            ok: false,
            items: Vec::new()
        }]
    );
}

#[test]
fn a_fetched_file_arrives_without_a_question_and_an_unasked_one_does_not() {
    let mut w = meshed("browse-fetch");
    let (pc, phone) = (w.id(1), w.id(0));
    // the phone does not let the PC send files here: a fetch still arrives (asked for here)
    assert!(w.nodes[0].set_rights(&pc, &[]).0);
    let now = w.now;
    let effects = w.nodes[0]
        .fetch(&pc, &["Fotos".into(), "a.png".into()], None, now)
        .unwrap();
    w.run(0, effects);
    let Some(Effect::FetchServe { peer, id, path }) = w.take(1).pop() else {
        panic!("the PC is asked for the file");
    };
    assert_eq!((peer.as_str(), path.len()), (phone.as_str(), 2));
    // no ticket from the launcher there (not shared): nothing goes out
    assert!(w.nodes[1].fetch_ready(&phone, id, None, now).is_empty());
    let file = w.file("a.png", b"png");
    let effects = w.nodes[1].fetch_ready(&phone, id, Some(&file), now);
    assert!(!effects.is_empty());
    w.run(1, effects);
    let seen = w.take(0);
    assert!(
        !seen.iter().any(|e| matches!(e, Effect::Incoming(_))),
        "no question for a file the person asked for: {seen:?}"
    );
    assert!(
        seen.iter().any(|e| matches!(e, Effect::Open { .. })),
        "{seen:?}"
    );
    assert_eq!(
        std::fs::read(w.dir.join("inbox0").join("a.png")).unwrap(),
        b"png"
    );
    // the same offer again, unasked: the phone refuses (the PC may not send files here)
    let other = w.file("b.png", b"png");
    let (outcome, effects) = w.nodes[1].send_file(&phone, &other, now);
    assert!(matches!(outcome, SendOutcome::Offered { .. }));
    w.run(1, effects);
    let seen = w.take(0);
    assert!(!seen
        .iter()
        .any(|e| matches!(e, Effect::Incoming(_) | Effect::Open { .. })));
    assert!(!w.dir.join("inbox0").join("b.png").exists());
}
