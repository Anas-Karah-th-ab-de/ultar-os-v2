//! The cells of the foreign service without a cell: arguments, mount points, the filter.

use super::view::mount_point;
use super::*;

#[test]
fn the_cells_of_foreign_packages_are_filtered_on_the_ultar_kernel() {
    assert_eq!(cell_filter(true), Some(ultar_sys::sysfilter::Profil::App));
    assert_eq!(cell_filter(false), None);
}

#[test]
fn only_the_cell_that_unpacks_keeps_the_right_to_later_files() {
    assert_eq!(kept(Mode::Inspect), 0);
    // what apt and dpkg close in the installation cell is on the medium, as everywhere
    assert_eq!(kept(Mode::Install), CELL_CHOWN);
    assert_eq!(kept(Mode::Clear), CELL_CHOWN);
    assert_eq!(kept(Mode::Unpack), CELL_CHOWN | LATE_FILES);
}

#[test]
fn mount_points_are_open_to_the_cell_whatever_the_umask() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("ultar-mp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("tmp")).unwrap();
    std::fs::set_permissions(root.join("tmp"), std::fs::Permissions::from_mode(0o1777)).unwrap();
    // the service's strict umask
    let old = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let inbox = mount_point(&root, INBOX_IN_CELL);
    let tmp = mount_point(&root, "/tmp");
    rustix::process::umask(old);
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!(inbox, Ok(root.join(INBOX_IN_CELL.trim_start_matches('/'))));
    assert_eq!(mode(&root.join("run")), 0o755);
    assert_eq!(
        mode(&root.join(INBOX_IN_CELL.trim_start_matches('/'))),
        0o755
    );
    // an existing directory keeps its mode
    assert_eq!(tmp, Ok(root.join("tmp")));
    assert_eq!(mode(&root.join("tmp")), 0o1777);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_job_survives_its_command_line_and_nothing_else_is_taken() {
    let job = CellJob {
        mode: Mode::Install,
        runtime: "/data/ultar/foreign/linux".into(),
        inbox: Some("/data/ultar/foreign/inbox/7".into()),
        net: true,
        program: vec!["/usr/bin/apt-get".into(), "install".into(), "-y".into()],
    };
    assert_eq!(CellJob::parse(&job.to_args()), Some(job.clone()));
    let mut bad = job.to_args();
    bad[1] = "root".into();
    assert_eq!(CellJob::parse(&bad), None);
    // only the installation cell may have the network
    let mut inspecting = job.to_args();
    inspecting[1] = "inspect".into();
    assert_eq!(CellJob::parse(&inspecting), None);
    let relative = CellJob {
        program: vec!["apt-get".into()],
        ..job
    };
    assert_eq!(CellJob::parse(&relative.to_args()), None);
}

#[test]
fn a_helper_that_cannot_start_is_an_error() {
    let job = CellJob {
        mode: Mode::Inspect,
        runtime: "/nonexistent".into(),
        inbox: None,
        net: false,
        program: vec!["/bin/true".into()],
    };
    assert!(run(
        Path::new("/nonexistent/helper"),
        &job,
        Duration::from_secs(1)
    )
    .is_err());
}
