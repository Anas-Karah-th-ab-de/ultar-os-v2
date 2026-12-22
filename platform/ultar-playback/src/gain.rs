//! The volume of one stream (`ultar-media`, OFFEN-PLAN 9.7e, `media.volume`): the samples of
//! a player are scaled before they go to the sound server, on top of the system volume.

/// The highest volume of a stream (thousandths): as the file is made.
pub const FULL: u32 = 1000;

/// `chunk` at `gain` thousandths (0: silence), without wrapping.
pub fn apply_gain(chunk: &[i16], gain: u32) -> Vec<i16> {
    if gain >= FULL {
        return chunk.to_vec();
    }
    chunk
        .iter()
        .map(|v| (i32::from(*v) * gain as i32 / FULL as i32) as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{Player, Status};

    #[test]
    fn the_volume_of_a_stream_scales_its_sound() {
        assert_eq!(
            apply_gain(&[1000, -1000, i16::MAX], FULL),
            [1000, -1000, i16::MAX]
        );
        assert_eq!(
            apply_gain(&[1000, -1000, i16::MIN], 500),
            [500, -500, i16::MIN / 2]
        );
        assert_eq!(apply_gain(&[1000, -1000], 0), [0, 0]);
        // the sound that reaches the server is the scaled one
        let dir = std::env::temp_dir().join(format!("ultar-gain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.sock");
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; ultar_audio_stream::HELLO_LEN];
            s.read_exact(&mut hello).unwrap();
            s.write_all(&ultar_audio_stream::Status::Ok.encode())
                .unwrap();
            let mut pcm = Vec::new();
            let _ = s.read_to_end(&mut pcm);
            pcm
        });
        let wav = crate::fixtures::wav(48_000, 1.0);
        let p = Player::start_with(
            Box::new(move |_, _| Ok((wav, "audio/wav".to_owned()))),
            None,
            &path.to_string_lossy(),
        );
        p.set_volume(0.25);
        assert_eq!(p.volume(), 0.25);
        p.set_muted(true);
        assert!(p.muted());
        let start = std::time::Instant::now();
        while p.status() != Status::Ended && start.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(p.status(), Status::Ended);
        drop(p);
        let pcm = server.join().unwrap();
        // what the server took after the first 200 ms ahead of the clock is silence
        let after = 48_000 * 2 * 2 * 6 / 10;
        assert!(pcm.len() > after, "{}", pcm.len());
        assert!(
            pcm[after..].iter().all(|b| *b == 0),
            "muted: only silence reached the server"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
