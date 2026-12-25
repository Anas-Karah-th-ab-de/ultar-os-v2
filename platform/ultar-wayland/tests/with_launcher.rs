//! The bridge with the launcher's own hand-over code at the other end of the files channel (the
//! other tests have a stand-in there): the program saved a large file and is asked to end, as when
//! the device goes off. The launcher sees that something is on its way back as long as the bridge
//! needs for it – so long it leaves the cell alone – and the person's file is whole.

mod common;

use common::Harness;
use rustix::process::{kill_process, Pid, Signal};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::cellfiles::CHANNEL_ENV;
use ultar_bus::messages::filepick::{split_request, Choice, Picked};
use ultar_launcher::cellfiles::answer_cell;
use ultar_launcher::handover::Handover;

const WAIT: Duration = Duration::from_secs(60);
const APP: &str = "app.foreign.exe-editor";
/// What the program writes: long enough on its way that the launcher is seen looking at it.
const SIZE: u64 = 64 << 20;

/// The launcher with the person's `areas`; whoever asks for a file gets `chosen`.
fn launcher(areas: PathBuf, chosen: &Path) -> (Arc<Handover>, UnixStream) {
    let handover = Arc::new(Handover::new(Some(areas), None));
    let (own, bridge) = UnixStream::pair().unwrap();
    let (serving, path) = (Arc::clone(&handover), chosen.display().to_string());
    std::thread::spawn(move || {
        let pick = |purpose, name: String, asker| {
            let files = |uri: &str, _| {
                let ticket = split_request(uri).1.unwrap().1.to_owned();
                let choice = Choice {
                    uri: String::new(),
                    path: path.clone(),
                    name: "Liste.txt".into(),
                };
                let picked = Picked {
                    ticket,
                    choice: Some(choice),
                    replace: false,
                };
                // the person chooses while the launcher goes on
                let handover = Arc::clone(&serving);
                std::thread::spawn(move || handover.picked(&picked, &|_, _| None));
                true
            };
            serving.pick_from_cell(APP, (purpose, &name), asker, &files);
        };
        answer_cell(own, APP, &serving, &pick, &|| {});
    });
    (handover, bridge)
}

/// Asks for the file as Wine's file dialog does, writes [`SIZE`] bytes and would stay.
fn program(dir: &Path) -> String {
    let script = format!(
        "#!/bin/sh\ncd \"$HOME/.ultar-files\" || exit 9\n\
         echo open >ask/1.new; mv ask/1.new ask/1.ask\n\
         until [ -e ask/1.done ]; do sleep 0.05; done\n\
         copy=$(sed -n 2p ask/1.done)\n\
         head -c {SIZE} /dev/zero >\"$copy\"; : >\"$HOME/saved\"\nexec sleep 60\n"
    );
    let path = dir.join("ultar-wine-app");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn the_launcher_sees_a_large_file_come_back_until_the_bridge_is_done() {
    let dir = std::env::temp_dir().join(format!("uwl-with-launcher-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (home, areas) = (dir.join("home"), dir.join("areas"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(areas.join("documents")).unwrap();
    let person = areas.join("documents/Liste.txt");
    std::fs::write(&person, "old").unwrap();
    let (handover, channel) = launcher(areas, &person);
    let env = [(CHANNEL_ENV, "0"), ("HOME", home.to_str().unwrap())];
    let input = OwnedFd::from(channel).into();
    let mut h = Harness::start_input("whole", &[&program(&dir)], &env, input);
    assert!(h.pump_until(WAIT, |_| home.join("saved").exists()));
    kill_process(Pid::from_child(&h.bridge), Signal::TERM).unwrap();
    // it is seen while the old file still stands there, and from then on without a gap to the
    // end of the bridge
    let (mut first, mut gaps) = (None, 0);
    assert!(h.pump_until(WAIT, |h| {
        let gone = !h.alive();
        let saves = handover.saving(Instant::now()).iter().any(|who| who == APP);
        if saves && first.is_none() {
            first = Some(std::fs::metadata(&person).unwrap().len());
        }
        gaps += usize::from(first.is_some() && !saves && !gone);
        gone
    }));
    assert_eq!((first, gaps), (Some(3), 0), "length then, gaps");
    assert_eq!(std::fs::metadata(&person).unwrap().len(), SIZE);
    assert!(!home.join("Ultar-unsaved").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
