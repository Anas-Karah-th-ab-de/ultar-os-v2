//! A computing job of another device runs in a cell or not at all – the decisions of the
//! mesh, with two devices on real sockets and a stand-in for the launcher's cells
//! (`common::net::TestCell`). The cell itself – what a job reaches in it, its limits, its
//! end – is tested where it is built: `ultar-launcher/tests/jobs.rs`.
mod common;
use common::net::{addr, dev, dir, pair, paired, until, Dev};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{Capability, DeviceKind, Right};
use ultar_mesh::compute::{Job, Outcome, LOCAL};

fn squares(tag: &str) -> Vec<Job> {
    (0..4)
        .map(|i| Job {
            id: format!("{tag}{i}"),
            program: "square".into(),
            args: vec![i.to_string()],
        })
        .collect()
}

/// Lets `phone` have `jobs` computed and waits for every result.
fn compute(phone: &mut Dev, pc: &mut Dev, jobs: Vec<Job>) -> Vec<Outcome> {
    assert!(phone.rt.compute(jobs));
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        until(&mut [phone, pc], "step", |_| true);
        if let Some(results) = phone.rt.computed() {
            return results;
        }
        assert!(Instant::now() < end, "timeout: run");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn lend(pc: &mut Dev, phone: &Dev) {
    let mut rights = ultar_mesh::trust::DEFAULT_RIGHTS.to_vec();
    rights.push(Right::Compute);
    assert!(pc.rt.node.set_rights(phone.rt.node.id(), &rights).0);
}

#[test]
fn a_job_of_another_device_runs_in_a_cell_or_not_at_all() {
    let d = dir("cell");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    pair(&mut phone, &mut pc);
    lend(&mut pc, &phone);
    let outputs = |results: &[Outcome]| -> Vec<String> {
        results.iter().map(|r| r.output.trim().to_owned()).collect()
    };

    // The computer has nowhere to build a cell: it is allowed to lend, has the program –
    // and still runs nothing. The phone does the work itself.
    pc.rt.set_job_cell(None);
    let results = compute(&mut phone, &mut pc, squares("a"));
    assert!(results.iter().all(|r| r.by == LOCAL), "{results:?}");
    assert_eq!(outputs(&results), ["0", "1", "4", "9"]);
    assert_eq!(pc.cell.ran.load(Ordering::SeqCst), 0);

    // Its launcher cannot build a cell (answers every job with "no cell"): the same.
    pc.cell.broken.store(true, Ordering::SeqCst);
    pc.rt.set_job_cell(Some(pc.cell.clone()));
    let results = compute(&mut phone, &mut pc, squares("b"));
    assert!(results.iter().all(|r| r.by == LOCAL), "{results:?}");
    assert!(
        pc.cell.unrun.load(Ordering::SeqCst) > 0,
        "the cell was asked"
    );
    assert_eq!(pc.cell.ran.load(Ordering::SeqCst), 0);

    // With cells every job runs in one, and its result goes back as before.
    pc.cell.broken.store(false, Ordering::SeqCst);
    let results = compute(&mut phone, &mut pc, squares("c"));
    let by_pc = results.iter().all(|r| r.by == pc.rt.node.id());
    assert!(by_pc, "{results:?}");
    assert_eq!(outputs(&results), ["0", "1", "4", "9"]);
    assert!(results.iter().all(|r| r.code == Some(0)));
    assert_eq!(pc.cell.ran.load(Ordering::SeqCst), 4);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn when_the_asking_device_leaves_its_job_is_ended_and_not_remembered() {
    let d = dir("cell-leave");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    pair(&mut phone, &mut pc);
    lend(&mut pc, &phone);
    let long = Job {
        id: "w".into(),
        program: "wait".into(),
        args: Vec::new(),
    };
    assert!(phone.rt.compute(vec![long]));
    until(&mut [&mut phone, &mut pc], "the job runs", |d| {
        d[1].cell.waiting().len() == 1
    });
    assert!(pc.cell.stopped().is_empty());

    // The phone goes away: the computer ends the job's cell.
    let effects = phone.rt.set_enabled(false);
    phone.host.extend(effects);
    phone.net.stop();
    until(&mut [&mut pc], "its cell is ended", |d| {
        d[0].cell.stopped() == d[0].cell.waiting()
    });

    // It comes back and asks for a job of the same id: that one runs – the ended one left
    // no result behind that could answer in its place.
    let keys = phone.keys.clone();
    drop(phone);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, Some(keys));
    phone.net.connect(addr(&pc));
    until(&mut [&mut phone, &mut pc], "back", |d| {
        // paired again, and the phone knows that the computer lends computing power
        let lends = |p: &ultar_bus::messages::mesh::Peer| {
            p.paired && p.reachable && p.capabilities.contains(&Capability::Compute)
        };
        paired(d[1], d[0]) && d[0].rt.node.state().peers.iter().any(lends)
    });
    let again = Job {
        id: "w".into(),
        program: "square".into(),
        args: vec!["3".into()],
    };
    let results = compute(&mut phone, &mut pc, vec![again]);
    assert_eq!(results[0].output.trim(), "9");
    assert_eq!(results[0].by, pc.rt.node.id());
    assert_eq!(pc.cell.stopped().len(), 1, "nothing else was stopped");
    std::fs::remove_dir_all(d).unwrap();
}
