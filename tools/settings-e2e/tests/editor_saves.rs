//! The editor's documents over the real hand-over code of the launcher and a real bus (tools may join both).

#[path = "../../../system/core/ultar-launcher/tests/handover_world/mod.rs"]
mod handover_world;

use handover_world::*;

/// The editor's window over the real launcher and bus (OFFEN-PLAN 11.1): the copy the launcher
/// moves onto the file is the editor's own save, a write of another program is not.
#[test]
fn the_editor_knows_its_own_save_from_a_change_of_another_program() {
    use std::os::unix::fs::PermissionsExt;
    use ultar_editor::doc::Doc;
    use ultar_pick::Kept;
    let w = world("editor", PASS);
    let path = w.write("documents/draft.txt", b"one");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)).unwrap();
    let kept = Kept::new(w.edit(&path), Some(w.editor.clone()));
    let mut doc = Doc::open_from(kept, "draft.txt").unwrap();
    for (text, whole) in [("two ", "two one"), ("three ", "two three one")] {
        doc.buffer.insert(text);
        doc.reindex();
        assert!(!doc.changed_outside());
        doc.save().unwrap();
        assert!(!doc.dirty() && !doc.changed_outside(), "its own save");
        assert_eq!(std::fs::read(&path).unwrap(), whole.as_bytes());
    }
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750, "the right to run it stays");
    // written in place by another program
    std::fs::write(&path, b"theirs").unwrap();
    assert!(doc.changed_outside());
    // "overwrite" after the question, and the file is the editor's again
    doc.save().unwrap();
    assert!(!doc.changed_outside());
    // replaced by another program (written beside it and moved onto it)
    let beside = w.write("documents/beside.txt", b"other");
    std::fs::rename(&beside, &path).unwrap();
    assert!(doc.changed_outside());
    assert!(w.copies("documents").is_empty(), "no copy left behind");
}
