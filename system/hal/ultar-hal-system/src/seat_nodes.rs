//! Where the seat's device nodes live, for `ultar-devd-seat`: the node files
//! below `/dev` (input event nodes, DRM cards, framebuffers, `uinput`) and the
//! sysfs entry of an input node (`/sys/class/input/<event>`), which tells
//! hardware from software devices (`/devices/virtual/` on Linux, the
//! virtual bus in `device/id/bustype` on both). Linux and the Ultar kernel
//! use the same file layout. Every path is relative to a root (`/`; a
//! prepared tree in tests).

use std::path::{Path, PathBuf};

/// Directories below `/dev` that hold seat nodes, with the prefix of the
/// node names (relative to `/dev`) found in them.
pub const NODE_DIRS: [(&str, &str); 3] =
    [("dev", ""), ("dev/input", "input/"), ("dev/dri", "dri/")];

/// The folder of the input event nodes.
pub const INPUT_DIR: &str = "/dev/input";

/// The node directory `/dev` below `root`.
pub fn dev_dir(root: &Path) -> PathBuf {
    root.join("dev")
}

/// The node of `devname` (relative to `/dev`) below `root`.
pub fn node_path(root: &Path, devname: &str) -> PathBuf {
    dev_dir(root).join(devname)
}

/// The sysfs entry of input node `event` (`event3`) below `root`.
pub fn input_class(root: &Path, event: &str) -> PathBuf {
    root.join("sys/class/input").join(event)
}

/// The device name file of an input node's sysfs entry (`input_class`).
pub fn input_name(class: &Path) -> PathBuf {
    class.join("device/name")
}

/// The file that makes the kernel announce input node `event` again (write
/// `change`).
pub fn input_uevent(root: &Path, event: &str) -> PathBuf {
    input_class(root, event).join("uevent")
}

/// True if the resolved sysfs path of a device belongs to a device made by
/// software (`uinput` and the like).
pub fn is_virtual_device(resolved: &Path) -> bool {
    resolved.to_string_lossy().contains("/devices/virtual/")
}

/// The user id that made a software input device (`device/ultar_creator`, written by the Ultar
/// kernel only); `None` for hardware and on Linux.
pub fn input_creator(class: &Path) -> Option<u32> {
    std::fs::read_to_string(class.join("device/ultar_creator"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// `BUS_VIRTUAL` of `struct input_id`, as sysfs writes it (`device/id/bustype`).
pub const BUS_VIRTUAL: &str = "0006";

/// The bus file of an input node's sysfs entry (`input_class`).
pub fn input_bustype(class: &Path) -> PathBuf {
    class.join("device/id/bustype")
}

/// True if the input node's sysfs entry says it sits on the virtual bus. The
/// Ultar kernel serves `/sys/class/input/<event>` as a directory (no link to
/// follow) and sets this bus for every `uinput` device, whatever its maker
/// declared (review S-4).
pub fn declares_virtual_bus(class: &Path) -> bool {
    std::fs::read_to_string(input_bustype(class)).is_ok_and(|bus| bus.trim() == BUS_VIRTUAL)
}

/// `DEVNAME` of a device event, relative to `/dev` (Linux sends it relative;
/// the absolute form is accepted too).
pub fn relative_devname(value: &str) -> &str {
    value.strip_prefix("/dev/").unwrap_or(value)
}

/// The sound card's running streams of the Ultar kernel (48 kHz, 16 bit,
/// stereo; one opener, right `sound`) below `root`.
pub fn pcm_node(root: &Path) -> PathBuf {
    node_path(root, "ultar/pcm")
}

/// The switch of the Ultar kernel that sums both channels into each before they reach the
/// card (`1` on, `0` off; right `sound`) below `root`.
pub fn pcm_mono_node(root: &Path) -> PathBuf {
    node_path(root, "ultar/pcm-mono")
}

/// The kernel's switch between the ends of the built-in card (speakers and socket).
pub fn pcm_ends_node(root: &Path) -> PathBuf {
    pcm_node(root).with_file_name("pcm-weg")
}

/// The first camera of the Ultar kernel (one MJPEG picture per read; one opener, right
/// `camera`) below `root`.
pub fn camera_node(root: &Path) -> PathBuf {
    node_path(root, "ultar/kamera")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_below_the_root() {
        let root = Path::new("/r");
        assert_eq!(
            node_path(root, "input/event1"),
            PathBuf::from("/r/dev/input/event1")
        );
        assert_eq!(
            input_class(root, "event1"),
            PathBuf::from("/r/sys/class/input/event1")
        );
        assert!(is_virtual_device(Path::new(
            "/sys/devices/virtual/input/input9/event5"
        )));
        assert!(!is_virtual_device(Path::new(
            "/sys/devices/pci0000:00/usb1/input/input3/event2"
        )));
        assert_eq!(
            input_bustype(Path::new("/sys/class/input/event5")),
            PathBuf::from("/sys/class/input/event5/device/id/bustype")
        );
        assert_eq!(relative_devname("/dev/fb0"), "fb0");
        assert_eq!(relative_devname("input/event2"), "input/event2");
    }
}
