//! Reproducible packages (P7.1): the same directory gives the same payload bytes, whatever the
//! order the files were made in, their times, modes beyond the executable bit and the umask.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn fill(root: &Path, names: &[&str], mode: u32) {
    for name in names {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("content of {name}\n")).unwrap();
        let exec = if name.ends_with(".sh") { 0o111 } else { 0 };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode | exec)).unwrap();
    }
}

#[test]
fn payload_does_not_depend_on_order_times_or_modes() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    fill(
        a.path(),
        &["README", "bin/run.sh", "share/b.txt", "share/a.txt", "z"],
        0o644,
    );
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fill(
        b.path(),
        &["z", "share/a.txt", "share/b.txt", "bin/run.sh", "README"],
        0o600,
    );
    let pa = ultar_pkg::pack_payload(a.path()).unwrap();
    let pb = ultar_pkg::pack_payload(b.path()).unwrap();
    assert!(pa == pb, "payloads differ");
}
