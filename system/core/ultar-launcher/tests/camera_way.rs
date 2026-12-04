//! S23: the camera has one way in – the camera service. An app that declares the camera
//! never keeps the kernel right (no node opens for it, none is bound into its cell); it gets
//! the camera service's socket instead, inside its cell or where it is without one.

use std::path::{Path, PathBuf};
use ultar_launcher::perm::{kernel_rights, KERNEL_CAMERA, KERNEL_SOUND};
use ultar_launcher::plan::{camera_socket, kept_rights, CAMERA_SOCKET};

#[test]
fn an_app_declaring_the_camera_keeps_no_camera_right() {
    let declared = kernel_rights(&["camera".into(), "sound".into()]).unwrap();
    let allowed = KERNEL_SOUND | KERNEL_CAMERA;
    let (keep, camera) = kept_rights(declared, allowed);
    assert!(camera, "it declared the camera");
    assert_eq!(keep & KERNEL_CAMERA, 0, "the right is never kept");
    assert_eq!(keep, KERNEL_SOUND, "the other rights stay");
    let (_, none) = kept_rights(kernel_rights(&["sound".into()]).unwrap(), allowed);
    assert!(!none);
    let (_, refused) = kept_rights(declared, KERNEL_SOUND);
    assert!(
        !refused,
        "a profile without the camera gives no socket either"
    );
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
