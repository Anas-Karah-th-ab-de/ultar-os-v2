//! The sound of an app from another system in the Android end to end: the test is the sound
//! server (one socket in a directory of its own, like `ultar-audiod --streams
//! app.foreign:profile`), the launcher binds that directory into the app's cell, and
//! `ultar-sound` (given by `ULTAR_FOREIGN_SOUND_BIN`, placed beside the bridge) plays through it.

use super::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use ultar_audio_stream::{Class, Direction, Hello, Status, HELLO_LEN};

/// What the test's sound server heard: (user id of the peer, its hello, bytes of PCM).
static HEARD: Mutex<Vec<(u32, Hello, usize)>> = Mutex::new(Vec::new());

fn program() -> Option<PathBuf> {
    std::env::var_os("ULTAR_FOREIGN_SOUND_BIN")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

/// Puts `ultar-sound` beside the bridge (when the script built it).
pub(super) fn place(bridge: &Path) {
    if let Some(bin) = program() {
        let to = bridge.join("ultar-sound");
        std::fs::copy(bin, &to).unwrap();
        std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Starts the test's sound server; the directory of its socket.
pub(super) fn serve(world: &World) -> PathBuf {
    let dir = world.path("sound");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sound.sock");
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
    std::thread::spawn(move || {
        for peer in listener.incoming() {
            let Ok(mut peer) = peer else { continue };
            let uid = ultar_service::peercred::peer_credentials(&peer).map_or(u32::MAX, |c| c.uid);
            let mut hello = [0u8; HELLO_LEN];
            if peer.read_exact(&mut hello).is_err() {
                continue;
            }
            let Some(hello) = Hello::decode(&hello) else {
                continue;
            };
            let _ = peer.write_all(&Status::Ok.encode());
            std::thread::spawn(move || {
                let mut bytes = 0;
                if hello.direction == Direction::Capture {
                    // the microphone: the same sample until the app stops recording
                    while bytes < 4_000_000 && peer.write_all(&[0x11u8; 1920]).is_ok() {
                        bytes += 1920;
                        std::thread::sleep(Duration::from_millis(10));
                    }
                } else {
                    let mut pcm = Vec::new();
                    let _ = peer.read_to_end(&mut pcm);
                    bytes = pcm.len();
                }
                HEARD.lock().unwrap().push((uid, hello, bytes));
            });
        }
    });
    dir
}

/// 5. … its sound reached the sound server, as the app's own user and as media only
pub(super) fn heard(_env: &Env, probe: &str, uid: u32) {
    if program().is_none() {
        println!("FOREIGN-ANDROID: sound SKIPPED (no ULTAR_FOREIGN_SOUND_BIN)");
        return;
    }
    assert_eq!(line(probe, "sound"), "0", "{probe}");
    assert!(common::wait_until_ok(|| HEARD
        .lock()
        .unwrap()
        .iter()
        .any(|h| h.1.direction == Direction::Play)));
    let played = |h: &&(u32, Hello, usize)| h.1.direction == Direction::Play;
    let (peer, hello, bytes) = *HEARD.lock().unwrap().iter().find(played).unwrap();
    assert_eq!(peer, uid, "the sound server sees the app's own user");
    assert_eq!(hello, Hello::new(Class::Media, Direction::Play, 48_000, 2));
    assert_eq!(bytes, 19_200);
    println!("FOREIGN-ANDROID: sound ok (played from the cell as uid {uid}, {bytes} bytes)");
}

/// Step 8, the microphone: the app the person allowed records what the sound server gives,
/// through ATL's `AudioRecord`, the area's ALSA device `pcm_ultar` and the socket in the
/// cell. `line` is what the app wrote ("mic 8000 heard").
pub(super) fn recorded(line: &str) -> bool {
    if program().is_none() {
        return false;
    }
    assert_eq!(
        line, "mic 8000 heard",
        "the app records the sound server's microphone"
    );
    let heard = HEARD.lock().unwrap();
    let mic = heard.iter().find(|h| h.1.direction == Direction::Capture);
    let (_, hello, bytes) = mic.expect("a recording stream was asked for and closed again");
    // an Android app's microphone has the echo taken out, as on a phone (`ultar-apk-run`)
    let mut asked = Hello::new(Class::Media, Direction::Capture, 48_000, 2);
    asked.echo_cancel = true;
    assert_eq!(*hello, asked);
    assert!(*bytes > 0);
    true
}
