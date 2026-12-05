//! S23: the camera has one way in – the camera service. An app that declares the camera
//! never keeps the kernel right (no node opens for it, none is bound into its cell); it gets
//! the camera service's socket instead, inside its cell or where it is without one.

use std::path::{Path, PathBuf};
use ultar_launcher::manifest::Manifest;
use ultar_launcher::perm::{kernel_rights, KERNEL_CAMERA, KERNEL_SOUND};
use ultar_launcher::plan::{camera_socket, kept_rights, CAMERA_SOCKET};
use ultar_launcher::profile::ProfileName;

#[test]
fn an_app_declaring_the_camera_keeps_no_camera_right() {
    let declared = kernel_rights(&["sound".into()]).unwrap();
    let (keep, camera) = kept_rights(declared, KERNEL_SOUND, true, true);
    assert!(camera, "it declared the camera and its profile offers it");
    assert_eq!(keep, KERNEL_SOUND, "the other rights stay");
    // a manifest that still names the kernel right never keeps it, whatever is allowed
    let old = kernel_rights(&["camera".into(), "sound".into()]).unwrap();
    let (keep, _) = kept_rights(old, KERNEL_SOUND | KERNEL_CAMERA, false, true);
    assert_eq!(keep & KERNEL_CAMERA, 0, "the right is never kept");
    let (_, none) = kept_rights(declared, KERNEL_SOUND, false, true);
    assert!(!none, "not declared: no socket");
    let (_, refused) = kept_rights(declared, KERNEL_SOUND, true, false);
    assert!(
        !refused,
        "a profile without the camera gives no socket either"
    );
}

#[test]
fn the_camera_app_declares_the_device_not_the_kernel_right() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps/ultar-camera/ultar-app.toml");
    // with the `exec` the release adds (tools/release/build-apps.sh)
    let text = std::fs::read_to_string(path).unwrap();
    let first = text.find("\n[").map_or(text.len(), |i| i + 1);
    let with = format!(
        "{}exec = \"/usr/bin/app\"\n\n{}",
        &text[..first],
        &text[first..]
    );
    let manifest = Manifest::parse(with.as_bytes()).unwrap();
    assert!(manifest.camera);
    assert_eq!(manifest.kernel_rights, 0);
    assert_eq!(ProfileName::System.profile().admit(&manifest), Ok(()));
}

#[test]
fn the_socket_is_the_camera_services() {
    let dir = Path::new("/run/ultar/camera/app.system");
    let (bind, socket) = camera_socket(dir, true);
    assert_eq!(bind.as_deref(), Some(dir), "bound into the cell");
    assert_eq!(socket, PathBuf::from("/.ultar-camera").join(CAMERA_SOCKET));
    let (bind, socket) = camera_socket(dir, false);
    assert_eq!(bind, None);
    assert_eq!(socket, dir.join("camera.sock"));
}

#[test]
fn the_shipped_files_agree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar");
    let launcher = std::fs::read_to_string(root.join("launcher.toml")).unwrap();
    assert!(launcher.contains("apps_camera = \"/run/ultar/camera/app.system\""));
    let camerad = std::fs::read_to_string(root.join("services/camerad.toml")).unwrap();
    assert!(camerad.contains("/run/ultar/camera/app.system/camera.sock"));
    // nobody but the camera service holds the kernel right
    for file in std::fs::read_dir(root.join("services")).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let rights = text.lines().find(|l| l.trim_start().starts_with("rights"));
        let holds = rights.is_some_and(|l| l.contains("\"camera\""));
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(holds, name == "camerad.toml", "{name}");
    }
}
