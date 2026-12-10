//! The vibration motor of a phone, through the two kernel interfaces the first Ultar OS used
//! (`ultar-init`'s rescue mode still pulses them directly):
//!
//! * `sys/class/timed_output/vibrator/enable`: write the milliseconds to vibrate (`0` stops).
//!   The driver stops the motor by itself when the time is up.
//! * An LED class device named `vibrator*` with the files `duration` and `activate` (Android
//!   kernels; mainline's transient trigger looks the same): write the milliseconds to
//!   `duration`, then `1` to `activate`; `0` to `activate` stops.
//!
//! Every pulse ends by itself in the kernel: no caller can leave the motor running. A motor
//! behind an input device with force feedback (mainline phones) is not driven here.
//!
//! Every path is relative to a root (`/` on a device, a prepared tree in tests).

use std::path::{Path, PathBuf};

/// The timed output control.
pub const TIMED: &str = "sys/class/timed_output/vibrator/enable";
/// The LED class directory.
pub const LEDS: &str = "sys/class/leds";
/// Longest pulse written in one go (longer wishes are cut).
pub const MAX_PULSE_MS: u32 = 5_000;
/// Most LED entries looked at.
const MAX_LEDS: usize = 64;

/// Where the motor is driven.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VibratorNode {
    /// The timed output control (its `enable` file).
    Timed(PathBuf),
    /// An LED class device (its directory, with `duration` and `activate`).
    Led(PathBuf),
}

impl VibratorNode {
    /// The files that are written (devd-seat gives them to the power service).
    pub fn controls(&self) -> Vec<PathBuf> {
        match self {
            VibratorNode::Timed(p) => vec![p.clone()],
            VibratorNode::Led(dir) => vec![dir.join("duration"), dir.join("activate")],
        }
    }
}

/// The vibration motor of the system below `root`, if it has one.
pub fn find(root: &Path) -> Option<VibratorNode> {
    let timed = root.join(TIMED);
    if timed.is_file() {
        return Some(VibratorNode::Timed(timed));
    }
    let mut leds: Vec<PathBuf> = std::fs::read_dir(root.join(LEDS))
        .map(|rd| rd.flatten().take(MAX_LEDS).map(|e| e.path()).collect())
        .unwrap_or_default();
    leds.sort();
    leds.into_iter()
        .find(|dir| {
            let named = dir
                .file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("vibrator"));
            named && dir.join("duration").is_file() && dir.join("activate").is_file()
        })
        .map(VibratorNode::Led)
}

/// Vibrates for `ms` milliseconds (cut to [`MAX_PULSE_MS`]); `0` stops a running pulse.
pub fn pulse(node: &VibratorNode, ms: u32) -> std::io::Result<()> {
    let ms = ms.min(MAX_PULSE_MS);
    match node {
        VibratorNode::Timed(p) => std::fs::write(p, ms.to_string()),
        VibratorNode::Led(dir) if ms == 0 => std::fs::write(dir.join("activate"), "0"),
        VibratorNode::Led(dir) => {
            std::fs::write(dir.join("duration"), ms.to_string())?;
            std::fs::write(dir.join("activate"), "1")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("vibrator-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn put(root: &Path, path: &str, value: &str) {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, value).unwrap();
    }

    fn read(root: &Path, path: &str) -> String {
        std::fs::read_to_string(root.join(path)).unwrap()
    }

    #[test]
    fn timed_output_first_and_cut_to_the_longest_pulse() {
        let root = tree("timed");
        put(&root, TIMED, "0");
        put(&root, "sys/class/leds/vibrator/duration", "0");
        put(&root, "sys/class/leds/vibrator/activate", "0");
        let node = find(&root).unwrap();
        assert_eq!(node.controls(), vec![root.join(TIMED)]);
        pulse(&node, 800).unwrap();
        assert_eq!(read(&root, TIMED), "800");
        pulse(&node, 60_000).unwrap();
        assert_eq!(read(&root, TIMED), "5000");
        pulse(&node, 0).unwrap();
        assert_eq!(read(&root, TIMED), "0");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_led_vibrator_gets_duration_then_activate() {
        let root = tree("led");
        put(&root, "sys/class/leds/vibrator/duration", "0");
        assert_eq!(find(&root), None, "without activate it is no vibrator");
        put(&root, "sys/class/leds/vibrator/activate", "0");
        put(&root, "sys/class/leds/white:flash/brightness", "0");
        let node = find(&root).unwrap();
        assert_eq!(node.controls().len(), 2);
        pulse(&node, 1000).unwrap();
        assert_eq!(read(&root, "sys/class/leds/vibrator/duration"), "1000");
        assert_eq!(read(&root, "sys/class/leds/vibrator/activate"), "1");
        pulse(&node, 0).unwrap();
        assert_eq!(read(&root, "sys/class/leds/vibrator/activate"), "0");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn no_vibrator_and_other_leds_are_not_one() {
        let root = tree("none");
        assert_eq!(find(&root), None);
        put(&root, "sys/class/leds/torch/duration", "0");
        put(&root, "sys/class/leds/torch/activate", "0");
        assert_eq!(find(&root), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
