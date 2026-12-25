//! The data disk follows no link by itself (`Ext4::plain`, N-56): the path walk did that before, in the view of who
//! asks. A link put in the place of a folder after the walk – the installation cell of a package can do that – led
//! out of the cell to the root of the disk before.

use crate::writer_tests::{e2fsck, mkfs, scratch, ONE};
use crate::{disk, set_disk, Ext4};
use std::os::unix::fs::MetadataExt;

#[test]
fn the_data_disk_finds_nothing_through_a_link() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("plain");
    let src = dir.join("src");
    for folder in ["bereich/usr", "dienst"] {
        std::fs::create_dir_all(src.join(folder)).unwrap();
    }
    std::fs::write(src.join("bereich/usr/datei"), "innen").unwrap();
    std::fs::write(src.join("dienst/geheim"), "aussen").unwrap();
    let link = |to: &str, at: &str| std::os::unix::fs::symlink(to, src.join(at)).unwrap();
    link("/dienst", "bereich/absolut");
    link("../dienst", "bereich/hinauf");
    link("usr/datei", "bereich/letzter");
    let img = mkfs(&dir, &["-b", "1024"], "16M", Some(&src));
    set_disk(std::fs::read(&img).unwrap());
    let follows = Ext4::probe(0, 0).unwrap();
    let plain = Ext4::probe(0, 0).unwrap().plain();
    assert!(plain.open_rw());
    let through = ["/bereich/absolut/geheim", "/bereich/hinauf/geheim", "/bereich/letzter"];
    for path in through {
        assert!(follows.lookup(path).is_some(), "{path}: another disk follows as before");
        assert!(plain.lookup(path).is_none(), "{path}: not on the data disk");
    }
    for path in ["/bereich/usr/datei", "/dienst/geheim", "/bereich/../dienst/geheim"] {
        assert!(plain.lookup(path).is_some(), "{path}");
    }
    // the link itself is there for the path walk (mkfs gives everything to who runs the test)
    let made = std::fs::symlink_metadata(src.join("bereich/hinauf")).unwrap();
    let (to, uid, gid) = plain.link_at("/bereich/hinauf").unwrap();
    assert_eq!((to.as_str(), uid, gid), ("../dienst", made.uid(), made.gid()));
    // nothing is made, changed or removed through one either
    assert!(plain.symlink("/bereich/absolut/neu", "x", (0, 0)).is_err());
    assert!(plain.unlink("/bereich/hinauf/geheim").is_err());
    assert!(plain.lookup("/dienst/geheim").is_some() && plain.lookup("/dienst/neu").is_none());
    std::fs::write(&img, disk()).unwrap();
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(&dir);
}
