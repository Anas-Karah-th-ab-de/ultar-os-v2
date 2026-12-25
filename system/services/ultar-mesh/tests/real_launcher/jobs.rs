//! A computing job of a paired device in a real cell of the real launcher (6.5b). Needs root and
//! the kernel's group tree, as `ultar-launcher/tests/jobs.rs`; elsewhere it says so.

use super::common::net::{dev, dir, until, Dev};
use super::device::{call, Device, Setup};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, PairBegin, Right, SetRights};
use ultar_mesh::compute::{Job, Outcome};
use ultar_svckit::testkit::{free_port, is_root};

/// A branch of the kernel's group tree for this test, gone with it. The Ultar kernel has a branch
/// for cells: there it lies in that one, beside the cells of the launcher that runs.
struct Tree(PathBuf);

impl Tree {
    fn make() -> Option<Self> {
        let name = format!("ultar-mesh-jobs-{}", std::process::id());
        let root = Path::new("/sys/fs/cgroup");
        let cells = Some(root.join("cells")).filter(|c| c.is_dir());
        let tree = Self(cells.as_deref().unwrap_or(root).join(name));
        std::fs::create_dir(&tree.0).ok()?;
        for controller in ["+memory", "+pids"].iter().filter(|_| cells.is_none()) {
            std::fs::write(tree.0.join("cgroup.subtree_control"), controller).ok()?;
        }
        std::fs::create_dir(tree.0.join("cells")).ok()?;
        tree.0.join("cells/pids.max").is_file().then_some(tree)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        for place in ["cells/job-0", "cells/job-1", "cells", ""] {
            let _ = std::fs::remove_dir(self.0.join(place));
        }
    }
}

fn compute(phone: &mut Dev, jobs: Vec<Job>) -> Vec<Outcome> {
    assert!(phone.rt.compute(jobs));
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        until(&mut [phone], "step", |_| true);
        if let Some(results) = phone.rt.computed() {
            return results;
        }
        assert!(Instant::now() < end, "timeout: the jobs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The phone meets the computer and is paired with it; the computer's id.
fn meet(phone: &mut Dev, pc: &Device, port: u16) -> String {
    pc.switch_on();
    phone
        .net
        .connect(format!("127.0.0.1:{port}").parse().unwrap());
    let seen = |d: &Dev| {
        let state = d.rt.node.state();
        state.peers.into_iter().find(|p| p.name == "Desk")
    };
    until(&mut [&mut *phone], "link", |d| {
        seen(d[0]).is_some_and(|p| p.reachable)
    });
    let id = seen(phone).unwrap().id;
    let code = call(&pc.shell, &PairBegin).unwrap().code;
    let (ok, effects) = phone.rt.node.pair_join(&id, &code);
    assert!(ok);
    phone.rt.apply(effects);
    until(&mut [&mut *phone], "pairing", |d| {
        seen(d[0]).is_some_and(|p| p.paired)
    });
    id
}

#[test]
fn a_job_of_a_paired_device_runs_in_a_cell_of_the_real_launcher() {
    let Some(tree) = is_root().then(Tree::make).flatten() else {
        eprintln!("NOT CHECKED – needs root and a group tree of the kernel");
        return;
    };
    let port = free_port();
    let setup = Setup {
        groups: Some(&tree.0),
        ..Setup::default()
    };
    let pc = Device::new("rechnen", "Desk", port, &setup);
    let program = pc.dir.join("jobs/square");
    let text = "#!/bin/sh\necho \"$(($1 * $1)) uid=$(id -u) areas=$(ls $2 2>/dev/null | wc -l)\"\n";
    std::fs::write(&program, text).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let d = dir("echt-rechnen");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let id = meet(&mut phone, &pc, port);
    // the computer writes the pairing down a moment after the phone has it
    pc.peer(|p| p.paired);
    let rights = SetRights {
        device: phone.rt.node.id().to_owned(),
        rights: vec![Right::Handoff, Right::Files, Right::Compute],
    };
    assert!(call(&pc.shell, &rights).unwrap().ok);
    until(&mut [&mut phone], "it lends", |d| {
        let state = d[0].rt.node.state();
        let lends = ultar_bus::messages::mesh::Capability::Compute;
        state.peers.iter().any(|p| p.capabilities.contains(&lends))
    });
    let areas = pc.dir.join("areas").display().to_string();
    let jobs = (2..6).map(|n| Job {
        id: format!("q{n}"),
        program: "square".into(),
        args: vec![n.to_string(), areas.clone()],
    });
    let results = compute(&mut phone, jobs.collect());
    assert!(
        results.iter().all(|r| r.by == id && r.code == Some(0)),
        "{results:?}"
    );
    for (n, result) in (2..6).zip(&results) {
        // a user of the jobs' own, the person's files are not there
        let square = format!("{} uid=5000", n * n);
        assert!(result.output.starts_with(&square), "{results:?}");
        assert!(result.output.ends_with("areas=0\n"), "{results:?}");
    }
    let _ = std::fs::remove_dir_all(d);
}
