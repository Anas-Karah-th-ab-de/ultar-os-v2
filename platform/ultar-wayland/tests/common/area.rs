//! Programs of the Linux area behind the bridge, both in the area as in a cell: the area read-only
//! as the root, `/tmp` and `/dev` fresh, everything as the app's own user, which has a name there
//! (`cell::view` of the launcher). The view is made for one test alone (own mounts, gone with it)
//! and needs root.

use super::Harness;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use ultar_compositor::keymap::Layout;
use ultar_compositor::{Config, RightsTable};
use ultar_surface::proto::Rights;

/// The app's user in the view.
const APP: u32 = 20_000;

/// `$1`: the area, `$2`: the test's directory, `/run` in the view; the rest: the command.
const VIEW: &str = r#"
set -e
area=$1 run=$2
shift 2
mount --make-rprivate /
mount --bind "$area" "$area"
mount --bind "$run" "$area/run"
mount -t tmpfs -o mode=1777 none "$area/tmp"
mount -t tmpfs none "$area/dev"
for n in null zero full random urandom tty; do
  : >"$area/dev/$n"; mount --bind /dev/$n "$area/dev/$n"
done
mkdir "$area/dev/pts"
mount -t devpts -o newinstance,ptmxmode=0666,mode=620 none "$area/dev/pts"
ln -s pts/ptmx "$area/dev/ptmx"
mount -t proc proc "$area/proc"
{ cat "$area/etc/passwd"; echo app:x:20000:20000:app:/run/home:/bin/sh; } >"$run/passwd"
{ cat "$area/etc/group"; echo app:x:20000:; } >"$run/group"
mount --bind "$run/passwd" "$area/etc/passwd"
mount --bind "$run/group" "$area/etc/group"
mount -o remount,bind,ro "$area"
chown -R 20000:20000 "$run"
exec chroot --userspec=20000:20000 "$area" /usr/bin/env -i "$@"
"#;

/// The area named by the variable `name`, or a word that the test was skipped.
pub fn area(name: &str) -> Option<String> {
    let area = std::env::var(name).ok();
    match &area {
        Some(_) => assert!(rustix::process::getuid().is_root(), "the view needs root"),
        None => eprintln!("skipped: {name} not set"),
    }
    area
}

/// The area named by `ULTAR_LINUX_AREA` if `program` is in it, or a word that the test was skipped.
pub fn area_with(program: &str) -> Option<String> {
    let area = area("ULTAR_LINUX_AREA")?;
    let there = Path::new(&area).join(&program[1..]).exists();
    if !there {
        eprintln!("skipped: {program} is not in the area");
    }
    there.then_some(area)
}

impl Harness {
    /// Starts the bridge in a view of `area` with `program` behind it, whose home (`/run/home`,
    /// outside [`Harness::home`]) holds the small files `state`; `files`: the channel to the
    /// launcher.
    pub fn in_area(
        name: &str,
        area: &str,
        (program, state): (&[&str], &[(&str, &str)]),
        files: Option<UnixStream>,
    ) -> Self {
        let mut rights = RightsTable::default();
        rights.grant(APP, Rights::CLIENT_HEADER);
        let config = Config {
            lang: ultar_ui::Lang::En,
            cursor: false,
            layouts: vec![Layout::English, Layout::Arabic, Layout::German],
            rights,
            ..Config::default()
        };
        let (dir, _, comp) = Harness::stage(name, "run/compositor", config);
        let run = dir.join("run");
        std::fs::create_dir(run.join("home")).unwrap();
        for (path, text) in state {
            let path = run.join("home").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("{text}\n")).unwrap();
        }
        std::fs::copy(env!("CARGO_BIN_EXE_ultar-wayland"), run.join("bridge")).unwrap();
        let log = std::env::var("ULTAR_WINE_LOG").unwrap_or_else(|_| "err+all,fixme-all".into());
        let mut cmd = Command::new("unshare");
        cmd.args("--mount --pid --fork --kill-child sh -c".split(' '))
            .args([VIEW, "view", area, run.to_str().unwrap()])
            .args(["PATH=/usr/bin:/bin", "HOME=/run/home", "LANG=en_US.UTF-8"])
            .args(["ULTAR_LANG=en", "LIBGL_ALWAYS_SOFTWARE=1"])
            .args(["USER=wine".to_owned(), format!("WINEDEBUG={log}")]);
        match files {
            Some(files) => cmd
                .arg("ULTAR_FILES_FD=0")
                .stdin(Stdio::from(OwnedFd::from(files))),
            None => cmd.stdin(Stdio::null()),
        };
        cmd.args("/run/bridge --compositor /run/compositor --runtime-dir /run --app-id".split(' '))
            .args(["test.app", "--"])
            .args(program)
            .stdout(Stdio::null());
        let bridge = cmd.spawn().unwrap();
        let socket = run.join("wayland-0");
        let mut h = Harness {
            comp,
            bridge,
            dir,
            socket,
        };
        let ok = h.pump_until(Duration::from_secs(20), |h| h.socket.exists());
        assert!(ok, "the bridge made its socket");
        h
    }

    /// The home of the program of [`Harness::in_area`] as the test sees it.
    pub fn home(&self) -> PathBuf {
        self.dir.join("run/home")
    }
}
