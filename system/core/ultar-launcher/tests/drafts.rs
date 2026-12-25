//! What an app shows and has not saved goes to another device as a draft (`FileOffer::draft`,
//! OFFEN-PLAN 6.4): a sealed copy in memory, handed over only after the person asked, once per
//! asking, and nothing of it lies in the person's folders here.

mod handover_world;

use handover_world::*;
use rustix::fs::{fcntl_add_seals, memfd_create, MemfdFlags, SealFlags};
use std::os::fd::AsFd;
use ultar_bus::messages::launcher::MAX_DRAFT_BYTES;
use ultar_pick::{offer_draft, Offering, DRAFT_SOON};

/// A file in memory with `bytes`, sealed with `seals`.
fn memory(bytes: &[u8], seals: SealFlags) -> OwnedFd {
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    let mut file = File::from(memfd_create("draft", flags).unwrap());
    file.write_all(bytes).unwrap();
    fcntl_add_seals(&file, seals).unwrap();
    file.into()
}

fn whole() -> SealFlags {
    SealFlags::SEAL | SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE
}

fn call(name: &str) -> FileOffer {
    FileOffer {
        service: "system.mesh".into(),
        draft: Some(name.into()),
        place: None,
    }
}

/// What the mesh gets for `offer` when the person asked: name, bytes, whether it is a draft.
fn taken(w: &World, offer: &str) -> (String, Vec<u8>, bool) {
    w.arm();
    let ticket = offer.to_owned();
    let call = FileSend { ticket };
    let (reply, mut fds) = w.mesh.call_with_fds(&call, &[], WAIT).unwrap();
    let mut file = File::from(fds.remove(0));
    let bytes = read(&mut file).unwrap();
    assert_eq!(bytes.len() as u64, reply.size);
    assert!(file.write_all(b"x").is_err(), "read-only");
    (reply.name, bytes, reply.draft)
}

#[test]
fn a_draft_goes_when_the_person_hands_over_and_lies_nowhere_here() {
    let w = world("draft", PASS);
    let first = offer_draft(&w.editor, "Brief.txt", b"first words").unwrap();
    assert!(refused(w.redeem(&first), ERROR_INVALID), "nobody asked");
    let brief = |text: &[u8]| ("Brief.txt".to_owned(), text.to_vec(), true);
    assert_eq!(taken(&w, &first), brief(b"first words"));
    assert!(refused(w.redeem(&first), ERROR_INVALID), "once per asking");
    // asked again it is there again, whole, from its beginning
    assert_eq!(taken(&w, &first), brief(b"first words"));
    // the next draft of the app takes its place; an app that ends leaves none
    let next = offer_draft(&w.editor, "Brief.txt", b"more words").unwrap();
    w.arm();
    assert!(refused(w.redeem(&first), ERROR_INVALID));
    assert_eq!(taken(&w, &next), brief(b"more words"));
    for area in ["documents", "downloads"] {
        let left = std::fs::read_dir(w.areas.join(area)).unwrap().count();
        assert_eq!(left, 0, "{area}");
    }
    w.handover.app_ended("app.editor");
    w.arm();
    assert!(refused(w.redeem(&next), ERROR_INVALID));
}

/// Only what nobody can change any more is a draft, and only under a name a file can have.
#[test]
fn an_open_file_a_changeable_copy_or_a_bad_name_is_no_draft() {
    let w = world("draft-bad", PASS);
    let secret = w.write("documents/other.txt", b"nobody chose it");
    let bad: [(&str, OwnedFd); 4] = [
        ("a file on the disk", File::open(&secret).unwrap().into()),
        ("not sealed", memory(b"x", SealFlags::empty())),
        ("can be written", memory(b"x", whole() - SealFlags::WRITE)),
        (
            "can be shortened",
            memory(b"x", whole() - SealFlags::SHRINK),
        ),
    ];
    for (what, fd) in &bad {
        let asked = w.editor.call_with_fds(&call("a.txt"), &[fd.as_fd()], WAIT);
        assert!(refused(asked, ERROR_INVALID), "{what}");
    }
    let good = memory(b"x", whole());
    for name in ["", "../a.txt", ".hidden", "a/b", "a\nb"] {
        let asked = w.editor.call_with_fds(&call(name), &[good.as_fd()], WAIT);
        assert!(refused(asked, ERROR_INVALID), "{name:?}");
    }
    let large = vec![0u8; MAX_DRAFT_BYTES as usize + 1];
    assert_eq!(offer_draft(&w.editor, "a.txt", &large), None);
    let large = memory(&large, whole());
    let asked = w
        .editor
        .call_with_fds(&call("a.txt"), &[large.as_fd()], WAIT);
    assert!(refused(asked, ERROR_INVALID), "too large");
}

/// The drafts of all apps together hold no more memory than two of the largest: the oldest goes.
#[test]
fn many_large_drafts_push_out_the_oldest() {
    let w = world("draft-many", PASS);
    let large = memory(&vec![7u8; MAX_DRAFT_BYTES as usize], whole());
    let small = memory(b"small", whole());
    let offer = |app, name, fd| {
        let offered = w.handover.offer((app, &[]), &call(name), Some(fd));
        offered.unwrap().offer
    };
    let first = offer("app.a", "a.bin", &large);
    let second = offer("app.b", "b.bin", &large);
    assert_eq!(taken(&w, &first).0, "a.bin");
    let third = offer("app.c", "c.bin", &small);
    assert_eq!(taken(&w, &third).0, "c.bin");
    w.arm();
    assert!(refused(w.redeem(&first), ERROR_INVALID));
    assert_eq!(taken(&w, &second).0, "b.bin");
}

/// The app's side: a document with changes is offered as a draft once it rests, the saved file
/// until then and again after a save; another document never goes under the old offer.
#[test]
fn an_app_offers_its_changes_once_they_rest() {
    let w = world("draft-offering", PASS);
    let chosen = w.write("documents/letter.txt", b"as saved");
    let file = w.edit(&chosen);
    let (bus, mut shown) = (&w.editor, Offering::default());
    let open = || file.try_clone().ok();
    let saved = shown.id(bus, Some("letter"), open).unwrap();
    let text = |text: &str| Some(("letter.txt".to_owned(), text.as_bytes().to_vec()));
    let never = || panic!("not yet");
    let at = Duration::from_secs;
    // typing: every change starts the wait anew, what was offered before stands
    let still = at(2) + DRAFT_SOON / 2;
    for (change, now) in [(1, at(1)), (2, at(2)), (2, still)] {
        let now = shown.draft(bus, (Some("letter"), change), now, never);
        assert_eq!(now.as_ref(), Some(&saved));
    }
    let rested = at(2) + DRAFT_SOON;
    let draft = shown.draft(bus, (Some("letter"), 2), rested, || text("changed"));
    let draft = draft.unwrap();
    assert_ne!(draft, saved);
    let expected = ("letter.txt".to_owned(), b"changed".to_vec(), true);
    assert_eq!(taken(&w, &draft), expected);
    // nothing changed: nothing is written again; the next change waits, the older draft stands
    for (change, second) in [(2, 9), (3, 10)] {
        let now = shown.draft(bus, (Some("letter"), change), at(second), never);
        assert_eq!(now.as_ref(), Some(&draft));
    }
    // saved: the file again
    let again = shown.id(bus, Some("letter"), open).unwrap();
    assert_eq!(taken(&w, &again).1, b"as saved");
    // another document, never saved: nothing of the old one goes under its name
    assert_eq!(shown.draft(bus, (None, 1 << 32), at(20), never), None);
    let new = shown.draft(bus, (None, 1 << 32), at(22), || text("new"));
    assert_eq!(taken(&w, &new.unwrap()).1, b"new");
}
