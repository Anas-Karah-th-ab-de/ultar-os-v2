//! With a pairing ends what was shared with that device (`docs/OFFEN-PLAN.md` 9.3): unpaired here
//! or there, also while the launcher does not run and over a new start of the mesh. Paired again,
//! the device begins with nothing. (G1, 2026-12-26: it had the old share again.)

use crate::device::{call, pair, Device};
use crate::met;
use ultar_bus::messages::launcher::{ShareAdd, ShareList};
use ultar_bus::messages::mesh::Unpair;
use ultar_bus::messages::mesh_browse::PeerBrowse;
use ultar_svckit::testkit::{wait_until, WAIT};

/// The person of `b` shares the folder "Reise" with the paired device.
fn shares(b: &Device) {
    let with = b.peer(|p| p.paired).id;
    let share = ShareAdd {
        place: "files://documents/Reise".into(),
        target: format!("mesh:{with}"),
    };
    call(&b.files, &share).unwrap();
}

/// What `a` sees of the device `desk`.
#[track_caller]
fn sees(a: &Device, desk: &str) -> Vec<String> {
    let look = PeerBrowse {
        device: desk.to_owned(),
        path: Vec::new(),
    };
    let shown = call(&a.files, &look).unwrap();
    assert!(shown.ok, "the other device did not answer");
    let items = shown.listing.items.into_iter();
    items.map(|i| i.name).collect()
}

fn unpair(at: &Device) {
    let device = at.peer(|p| p.paired).id;
    assert!(call(&at.shell, &Unpair { device }).unwrap().ok);
}

fn nothing_shared(b: &Device) -> bool {
    wait_until(WAIT, || {
        call(&b.files, &ShareList).unwrap().shares.is_empty()
    })
}

#[test]
fn a_device_that_is_paired_again_sees_nothing_of_what_it_had() {
    let (a, mut b, desk) = met("ende");
    std::fs::create_dir(b.dir.join("areas/documents/Reise")).unwrap();
    shares(&b);
    assert_eq!(sees(&a, &desk), ["Reise"]);
    // here, there
    for side in ["here", "there"] {
        unpair(if side == "here" { &b } else { &a });
        assert!(nothing_shared(&b), "unpaired {side}: the share goes on");
        // (both know it before they are paired again)
        for device in [&a, &b] {
            device.peer(|p| !p.paired);
        }
        assert_eq!(pair(&a, &b, "Desk"), desk, "the same device");
        assert!(sees(&a, &desk).is_empty(), "unpaired {side}");
        shares(&b);
        assert_eq!(sees(&a, &desk), ["Reise"]);
    }
    // the launcher does not run, and the mesh starts again before it does
    b.stop_launcher();
    unpair(&b);
    b.start_mesh();
    b.start_launcher();
    assert!(nothing_shared(&b), "the launcher heard of it afterwards");
}
