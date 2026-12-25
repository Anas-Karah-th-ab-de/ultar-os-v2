//! The exchange of the areas and what the next start makes of a power cut. (The cells and the
//! kernel's part: `tools/kern-test/auspacken.sh`.)

use super::*;
use std::cell::{Cell, RefCell};

/// A root of the service of its own; it goes with the test.
struct Root(Layout);

impl Root {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ultar-place-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let layout = Layout::new(&dir);
        layout.ensure().unwrap();
        Self(layout)
    }

    /// A Linux area of `version` at `name`.
    fn area(&self, name: &str, version: &str) {
        let at = self.0.root.join(name);
        for d in ["usr/bin", "var/lib/dpkg", "etc"] {
            std::fs::create_dir_all(at.join(d)).unwrap();
        }
        std::fs::write(at.join("var/lib/dpkg/status"), "").unwrap();
        std::fs::write(at.join("etc/ultar-runtime"), format!("version={version}\n")).unwrap();
    }

    /// The versions at `linux`, `linux.new` and `linux.old` (empty: none).
    fn is(&self) -> [String; 3] {
        ["linux", NEW, OLD].map(|name| field_in(&self.0.root.join(name), "version"))
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0.root);
    }
}

fn io_error() -> std::io::Error {
    std::io::Error::from_raw_os_error(5)
}

#[test]
fn an_area_gets_its_name_when_all_of_it_is_on_the_medium() {
    let root = Root::new("order");
    root.area("linux", "1");
    root.area(NEW, "2");
    let seen = RefCell::new(Vec::new());
    let sync = |at: &Path| {
        let of = at.file_name().unwrap().to_string_lossy().into_owned();
        seen.borrow_mut().push((of, root.is()));
        Ok(())
    };
    assert_eq!(exchange(&root.0, &sync), Ok(()));
    let seen = seen.into_inner();
    // asked for the new area before anything is renamed, and for the names after both
    assert_eq!(seen.len(), 2);
    assert_eq!(
        (seen[0].0.as_str(), &seen[0].1),
        (NEW, &["1", "2", ""].map(String::from))
    );
    assert_eq!(seen[1].1, ["2", "", "1"].map(String::from));
    assert_eq!(root.is(), ["2", "", "1"].map(String::from));
}

#[test]
fn an_area_the_disk_refused_never_gets_its_name() {
    let root = Root::new("refused");
    root.area("linux", "1");
    root.area(NEW, "2");
    assert_eq!(
        exchange(&root.0, &|_| Err(io_error())),
        Err(Failure::Internal)
    );
    assert_eq!(root.is(), ["1", "2", ""].map(String::from));
    let full = || std::io::Error::from(std::io::ErrorKind::StorageFull);
    assert_eq!(exchange(&root.0, &|_| Err(full())), Err(Failure::Space));
    assert_eq!(root.is(), ["1", "2", ""].map(String::from));
    // refused after the names were given: said, too
    let asked = Cell::new(0);
    let second = |_: &Path| match asked.replace(asked.get() + 1) {
        0 => Ok(()),
        _ => Err(io_error()),
    };
    assert_eq!(exchange(&root.0, &second), Err(Failure::Internal));
    assert_eq!(asked.get(), 2);
}

#[test]
fn a_new_area_that_cannot_be_renamed_leaves_the_old_one_in_its_place() {
    let root = Root::new("stuck");
    root.area("linux", "1");
    root.area(NEW, "2");
    let gone = |at: &Path| std::fs::remove_dir_all(at);
    assert_eq!(exchange(&root.0, &gone), Err(Failure::Internal));
    assert_eq!(root.is(), ["1", "", ""].map(String::from));
}

#[test]
fn a_cut_between_the_renames_gives_the_old_area_its_name_back() {
    let root = Root::new("cut");
    root.area(OLD, "1");
    root.area(NEW, "2");
    assert!(recover(&root.0));
    assert_eq!(root.is(), ["1", "2", ""].map(String::from));
    // with an area in its place nothing is renamed: the old one is to go
    root.area(OLD, "0");
    assert!(recover(&root.0));
    assert_eq!(root.is(), ["1", "2", "0"].map(String::from));
    // and half an area is none
    let half = Root::new("half");
    std::fs::create_dir_all(half.0.root.join(OLD).join("usr/bin")).unwrap();
    assert!(recover(&half.0));
    assert!(!half.0.runtime().exists());
}

#[test]
fn the_start_finds_what_a_cut_left_behind() {
    let root = Root::new("left");
    assert!(leftovers(&root.0).is_empty());
    root.area("linux", "1");
    root.area(NEW, "2");
    let copy = root.0.inbox().join("runtime-1");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("runtime.tar.gz"), b"x").unwrap();
    assert_eq!(leftovers(&root.0), [root.0.root.join(NEW), copy.clone()]);
    let ctx = Ctx {
        layout: root.0.clone(),
        helper: "/nonexistent/helper".into(),
        sources: Vec::new(),
        trusted: "/nonexistent/keys".into(),
        room: "/nonexistent/room".into(),
    };
    tidy(&ctx, std::slice::from_ref(&copy));
    assert!(!copy.exists() && root.0.inbox().exists());
    assert_eq!(root.is(), ["1", "2", ""].map(String::from));
}

#[test]
fn a_full_or_failing_disk_is_not_called_a_damaged_file() {
    use std::io::ErrorKind as K;
    let ran = |code| {
        let output = Vec::new();
        Ok(cellrun::Ran { code, output })
    };
    let told = |kind| failure_of(&ran(Some(crate::component::exit_code(kind))), u64::MAX);
    assert_eq!(told(K::StorageFull), Failure::Space);
    for kind in [K::InvalidData, K::UnexpectedEof, K::Other] {
        assert_eq!(told(kind), Failure::Damaged, "{kind:?}");
    }
    assert_eq!(told(io_error().kind()), Failure::Internal);
    assert_eq!(told(K::OutOfMemory), Failure::Internal);
    // the cell did not start, or ran out of time
    assert_eq!(failure_of(&Err(io_error()), FULL), Failure::Internal);
    assert_eq!(failure_of(&ran(None), FULL), Failure::Internal);
    // … because there was no room for the folders of the cell
    assert_eq!(failure_of(&Err(io_error()), 0), Failure::Space);
    // unpacked, but no area of the signed version
    assert_eq!(failure_of(&ran(Some(0)), 0), Failure::Damaged);
}
