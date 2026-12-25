//! Makes a symbolic link on a disk in Ultar, for the tests that check links are refused
//! (`ultar_svckit::testkit::link`). It runs as root on a device or in QEMU.
//!
//! ```text
//! zellverweis TARGET LINK
//! ```
//!
//! The Ultar kernel lets only a cell make a link on a disk, and a cell that keeps `cell_chown`
//! makes root's (`kernel/ultar-kern/src/isolation/links.rs`): the links of the packages in the
//! Linux area come about like this. This program takes the same way – a mount namespace of its
//! own, in which the folder of the link is a mount of its own – and ends, the link stays. A link
//! of root's is followed by everybody, so what refuses it is the code under test and not the
//! kernel, which stops everybody but the app itself at an app's link.

use std::path::Path;
use std::process::ExitCode;
use ultar_sys::cell::{bind, make_mounts_private, unshare, BindMode, Namespaces};

fn link(target: &Path, at: &Path) -> Result<(), String> {
    let folder = at.parent().ok_or("the link has no folder")?;
    let namespaces = Namespaces {
        mount: true,
        ..Namespaces::default()
    };
    unshare(namespaces).map_err(|e| format!("mount namespace: {e:?}"))?;
    make_mounts_private().map_err(|e| format!("private mounts: {e:?}"))?;
    bind(folder, folder, BindMode::WritableNoExec)
        .map_err(|e| format!("{}: {e:?}", folder.display()))?;
    std::os::unix::fs::symlink(target, at).map_err(|e| format!("{}: {e}", at.display()))
}

fn main() -> ExitCode {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    let [target, at] = words.as_slice() else {
        eprintln!("zellverweis TARGET LINK");
        return ExitCode::from(2);
    };
    match link(Path::new(target), Path::new(at)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("zellverweis: {why}");
            ExitCode::FAILURE
        }
    }
}
