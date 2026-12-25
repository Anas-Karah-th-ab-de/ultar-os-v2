use super::*;

/// The files as the Ultar kernel writes them (`kernel/ultar-kern/src/procfs.rs`).
const ULTAR_STATUS: &str = "Name:\tultar-calendard\nState:\tS\nPid:\t42\nPPid:\t1\n\
Uid:\t822\t822\t822\t822\nGid:\t822\t822\t822\t822\nUltarRights:\t00000\nSeccomp:\t2\n\
VmRSS:\t2048 kB\nThreads:\t3\nvoluntary_ctxt_switches:\t5\nnonvoluntary_ctxt_switches:\t1\n";
const ULTAR_DEV: &str = "Inter-|   Receive   |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n  eth0: 1000 10 0 0 0 0 0 0 500 5 0 0 0 0 0 0\n    lo: 9 9 0 0 0 0 0 0 9 9 0 0 0 0 0 0\n";

#[test]
fn the_kernels_files_are_read() {
    let stat = "cpu  300 0 0 700 0 0 0 0 0 0\nbtime 0\nprocesses 12\n";
    assert_eq!(cpu_times(stat), Some((300, 1000)));
    assert_eq!(cpu_times("nothing"), None);
    assert!(core_times(stat).is_empty());
    let stat = "cpu  300 0 0 700 0\ncpu0 100 0 0 400 0\ncpu1 200 0 0 300 0\n\
                btime 0\ncpufreq 1 2 3 4\n";
    assert_eq!(core_times(stat), [(100, 500), (200, 500)]);
    let meminfo = "MemTotal:        8000 kB\nMemFree:         2000 kB\nMemAvailable:    3000 kB\n";
    assert_eq!(memory(meminfo), (8000 * 1024, 3000 * 1024));
    assert_eq!(memory("MemTotal: 10 kB\nMemFree: 4 kB\n"), (10240, 4096));
    assert_eq!(uptime_ms("12.34 12.34\n"), 12_340);
    assert_eq!(uptime_ms("garbage"), 0);
    assert_eq!(processors("processor\t: 0\n\nprocessor\t: 1\n"), 2);
    assert_eq!(processors(""), 1);
    let n = net(ULTAR_DEV);
    assert_eq!(n.len(), 1);
    assert_eq!(n["eth0"], (1000, 500));
}

#[test]
fn a_process_is_read_from_status_and_schedstat() {
    let p = process(42, ULTAR_STATUS, Some("123456 7 8\n")).unwrap();
    assert_eq!(p.name, "ultar-calendard");
    assert_eq!((p.pid, p.ppid, p.uid, p.threads), (42, 1, 822, 3));
    assert_eq!(p.memory_bytes, 2048 * 1024);
    assert_eq!(p.run_ns, 123_456);
    // without schedstat it still counts, at zero time
    assert_eq!(process(42, ULTAR_STATUS, None).unwrap().run_ns, 0);
    // a status without ids is not a process to show
    assert!(process(1, "Name:\tx\nPPid:\t0\n", None).is_none());
}

#[test]
fn shares_between_two_readings() {
    let raw = |pid, run_ns| Raw {
        pid,
        ppid: 1,
        name: "p".into(),
        uid: 900,
        memory_bytes: 0,
        threads: 1,
        run_ns,
        disk: Moved {
            read: run_ns / 1000,
            written: 0,
        },
    };
    let mut before = Reading {
        cpu: Some((100, 1000)),
        cores: vec![(0, 500), (100, 500)],
        gpu_ns: Some(0),
        processes: vec![raw(5, 0), raw(6, 0)],
        ..Reading::default()
    };
    before.net.insert("eth0".into(), (0, 0));
    let mut now = Reading {
        cpu: Some((350, 2000)),
        cores: vec![(0, 1000), (350, 1000)],
        gpu_ns: Some(250_000_000),
        processes: vec![raw(5, 500_000_000), raw(7, 1)],
        ..Reading::default()
    };
    now.net.insert("eth0".into(), (2000, 1000));
    let s = shares(&before, &now, Duration::from_secs(1));
    assert_eq!(s.cpu, Some(250));
    assert_eq!(s.cores, [0, 500]);
    assert_eq!(s.gpu, Some(250));
    assert_eq!(s.per_process.get(&5), Some(&500));
    // a new process has no share yet, a gone one none at all
    assert!(!s.per_process.contains_key(&7) && !s.per_process.contains_key(&6));
    assert_eq!(s.disk[&5].read, 500_000);
    assert!(!s.disk.contains_key(&7) && !s.disk.contains_key(&6));
    assert_eq!(s.net["eth0"], (2000, 1000));
    let list = interfaces(&now, &s);
    assert_eq!(list[0].rx_total, 2000);
    assert_eq!(list[0].tx_per_s, 1000);
    assert_eq!(permille(1, 0), None);
}

#[test]
fn a_tree_in_a_directory() {
    let root = std::env::temp_dir().join(format!("ultar-taskd-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("42")).unwrap();
    std::fs::create_dir_all(root.join("net")).unwrap();
    std::fs::create_dir_all(root.join("ultar")).unwrap();
    std::fs::create_dir_all(root.join("self")).unwrap();
    std::fs::write(root.join("42/status"), ULTAR_STATUS).unwrap();
    std::fs::write(root.join("42/schedstat"), "1000 0 1\n").unwrap();
    std::fs::write(root.join("42/io"), "read_bytes: 512\nwrite_bytes: 7\n").unwrap();
    let disks = "259 0 nvme0 1 0 2 0 1 0 4 0 0 1 1\n";
    std::fs::write(root.join("diskstats"), disks).unwrap();
    std::fs::write(root.join("ultar/gpu_bytes"), "4096\n").unwrap();
    std::fs::write(root.join("stat"), "cpu  1 0 0 3 0 0 0 0 0 0\n").unwrap();
    std::fs::write(root.join("net/dev"), ULTAR_DEV).unwrap();
    std::fs::write(root.join("ultar/gpu_busy_ns"), "77\n").unwrap();
    let r = Tree::new(&root).read();
    assert_eq!(r.processes.len(), 1);
    assert_eq!(r.cpu, Some((1, 4)));
    assert_eq!((r.gpu_ns, r.gpu_bytes), (Some(77), Some(4096)));
    let moved = r.processes[0].disk;
    assert_eq!((moved.read, moved.written), (512, 7));
    assert_eq!(r.disks["nvme0"].moved.written, 2048);
    assert_eq!(r.processors, 1);
    assert_eq!(Tree::new(root.join("none")).read().processes, Vec::new());
    let _ = std::fs::remove_dir_all(&root);
}

/// The machine this runs on: Linux writes the same files.
#[test]
fn the_running_machine_has_processes() {
    if !Path::new("/proc/self/status").exists() {
        return;
    }
    let r = Tree::new("/proc").read();
    let me = std::process::id();
    assert!(r.processes.iter().any(|p| p.pid == me), "own process");
    assert!(r.memory.0 > 0 && r.cpu.is_some());
}
