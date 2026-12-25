# ultar-media – the media player (app id `media`)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Status: 2026-12-24 ("Open…" in the window; branch `offen/w4-medien`, Linux) / 2026-12-23 (Matroska, B pictures, lists with subfolders; branch `offen/prod-apps2`, Linux) / 2026-12-21 (sound of camera videos, OFFEN-PLAN 4.1c, branch `offen/ent1-entscheidungen`; Linux) · 2026-12-21 (UI-9, approved boards, branch `offen/ui9-dateien-tafeln`, Linux tests on the builder) · 2026-12-21 (FN-9, branch `offen/fn9-dateien` from `main` 93c369e, Linux tests) · 2026-12-10 · checked against `main` 1b79a82d · Evidence: Linux (2026-12-10: `ultar-playback` 24, `ultar-place` 2, `ultar-media` 12 tests green, without a sound server; 2026-12-21: `ultar-playback` with the AVI sound tests, server 192.168.10.163)

## Purpose

Plays the sound or video file "Files" hands over (`files://<area>/<path>`), steps through the music
and videos of its folder, pauses and moves in the file. It is the default app of the kinds "music"
and "video" (`Kind::default_app`, `apps.default.music` / `apps.default.video`).

## Structure

The player lives in **`platform/ultar-playback`**; the media app and the browser
(`apps/ultar-web/src/media`, which keeps only its sound relay) both use it.
- `audio.rs`: symphonia 0.5 (MPL-2.0, pure Rust): MP3, AAC (MP4/M4A), FLAC, Vorbis (Ogg), WAV/PCM,
  sound tracks of Matroska/WebM; resampled to 48 kHz stereo.
- `video.rs`: the `mp4` crate (MIT) for the container, OpenH264 (BSD-2, built from source) for H.264;
  an AVI file (by its head `RIFF … AVI `) goes to `avi.rs`.
- `avi.rs`: Motion JPEG in AVI, as the camera app records it. The RIFF chunks are walked within the
  file's real length; the pictures come from the index (`idx1`, offsets from `movi` or from the
  file's start) or, without one, from walking the `movi` list (a cut file, a recording that was
  never finished). Pictures without Huffman tables get the standard ones (`ultar-mjpeg`), each one
  is decoded by `zune-jpeg` (0.5, pure Rust, already the apps' JPEG decoder; at most 8192 a side
  and 16 M pixels, a picture at most 16 MiB). Every picture is a key picture: moving is exact. The
  rate comes from the stream header (else the main header, else 30 a second).
- `sink.rs`: a media stream of `ultar-audiod` (`ultar-audio-stream`) at the app's own socket
  (`/run/ultar/audio/app.media.sock`, `app.rs` `SOUND_SOCKET`; until 2026-12-24 the browser's, where the server
  refused the player: every file was silent on the system); without a sound server the clock still runs.
- `audio.rs`, Opus (Ogg Opus `.opus`/`.ogg`, mono and stereo): the container is symphonia's, the decoder
  the `opus-decoder` crate (0.1, pure Rust, no unsafe, MIT/Apache-2.0); pre-skip honoured.
- **`source.rs`** (`Source::File`: the file is read with `pread` as it plays,
  each thread at its own position – a long film does not have to fit into the memory; the browser
  keeps `Source::Memory`); **moving in the file** (`Player::seek`: the clock jumps, the sound goes
  on at the packet, the pictures at the key picture before it; a paused file shows the picture at
  the new place; an ended one plays again), `Player::open`, `fixtures` (feature, for tests).
- `platform/ultar-place`: files:// URIs below the granted areas, opened one name at a time with
  `openat(O_NOFOLLOW)`; the picture viewer uses it too.
- `tools/check-layers.toml`: apps may use these two platform crates (as `ultar-textview`).

### The window (`apps/ultar-media`)

- `app.rs`: the state, commands (previous, −10 s, play/pause, +10 s, next), keys (space or K,
  arrows ±10 s following the line in Arabic, Page Up/Down for the folder), `poll` (asks the player;
  100 ms, 15 ms while pictures come). A sound file that ended is followed by the next file.
- `app_bar.rs`: name and count above; below, in thumb reach, time + slider, then the commands,
  centred, play/pause as the one main action (gold), the rest quiet (DESKTOP-SPEC §3/§4).
- `app_open.rs`: opening a file by its place, and one the person chose in the system's picker.
- `app_subs.rs`: the subtitle tracks found inside a Matroska file and the line shown now.
- `frame.rs`: the video picture fitted into the window (letterbox, nearest pixel).
- `files.rs`: which endings the app takes (what the launcher sends as music/video).
- `subtitles.rs`: the `.srt` file beside the video.

## Behaviour and limits

- **Formats**: sound MP3, AAC (MP4/M4A), FLAC, Vorbis (Ogg), Opus (Ogg), WAV/PCM, sound tracks of
  Matroska/WebM; video H.264 in MP4 and Matroska (`mkv.rs`, since 2026-12-23) and Motion JPEG
  in AVI (the camera's recordings, since 2026-12-10). Other video formats (VP8/VP9/AV1 in WebM, H.265, an AVI with
  another codec, the rest) are named and refused.
- **B pictures** (nearly every film): shown in the order of their times (`h264.rs`); before 2026-12-23 they came in the
  order of the file. The edit list of an MP4 (`elst`) shifts the pictures.
- **AVI**: its sound is played when it is 16-bit PCM (1–2 channels, 8–192 kHz) – what the camera
  records after the yes to the microphone since 2026-12-21 (`avi_sound.rs`: the `auds` stream of the
  head, its `NNwb` chunks in file order, resampled to 48 kHz stereo like every other sound; `audio.rs`
  `AudioStream` picks it for an AVI). Another sound codec in an AVI (MP3, ADPCM) stays silent, the
  pictures play. Picture and sound start together; there is no time stamp per block, so the lips are
  only as close as the recorder kept both streams. An AVI that cannot be read – cut inside its head, no picture among the first
  16 that decodes – is "cannot be played" with its type (`video/x-msvideo`); the window does not
  tell "damaged" from "not supported" (as for other files). A cut recording plays the pictures it
  still holds. An AVI 2.0 file (OpenDML, over 1 GiB, from other cameras) is read in its first part
  only (the camera writes one part up to 3 GiB).
- **Subtitles**: `<video name>.srt` beside the video is read (at most 2 MiB, 20 000 lines, 300
  characters a line; markup taken out; a link is not followed) and its line shown below the picture
  (`subtitles.rs`). Also `.vtt`, `.ass`/`.ssa` and the text tracks inside MP4 and Matroska/WebM (S_TEXT/UTF8,
  ASS/SSA, WebVTT; `mkv/lines.rs`), found on a thread of its own; choosing among them: see the boards below.
- **Playlist**: the media files of the folder in name order are the list (previous/next, a song is
  followed by the next file). Saved lists, random order and repeat: see the boards below.

### Security

- Reads only: manifest without bus and network, places read-only.
- Every URI and every file is hostile input: `..`, encoded `/`, control characters, other schemes
  are refused; a link (file, folder, area) is never followed; a pipe or device is not opened.
- The decoders run in the app's cell (512 MiB). A file that is not what its name says gives
  "format not supported", never a panic (tested with a text named `.mp3`, and with 300 damaged and
  cut camera recordings in `avi_tests.rs`).

### Not there

VP8/VP9/AV1 video and H.265 (see below), MP4 with fragmented (`moof`) layout,
choosing among several sound tracks, picture subtitles (PGS, VobSub), cover art, background playing with the window closed, hardware decoding, a slider without its value text
(the toolkit's slider always writes one). In Arabic the bar follows the line (previous at the
right); whether media controls should rather stay left-to-right is the owner's call.

### Why VP9, AV1 and H.265 are missing

- **AV1**: `rav1d` (the Rust port of dav1d, BSD-2-Clause) offers a C interface (unsafe calls, which this
  workspace forbids in apps and platform crates). The fork with a safe interface, `rav1d-safe` (0.5.7, looked at on
  2026-12-23: `forbid(unsafe_code)`, 784 of 803 dav1d vectors), is AGPL-3.0 or commercial for what it adds: not a
  licence this system takes. Needs: a wrapper of our own around `rav1d` in a crate where unsafe is allowed and
  reviewed, its assembly (nasm) in the image builders, tests with the dav1d vectors and damaged files. The WebM reader
  exists since 2026-12-23 (`mkv.rs`).
- **VP9**: no decoder in Rust that gives pictures (`oximedia-codec` 0.1.7, looked at on 2026-12-23, only takes the stream
  apart); the others wrap libvpx (BSD-3-Clause, C). Needs the owner's yes to a C decoder, best in a cell of its own.
- **H.265**: no permissively licensed decoder in Rust, and the codec carries patent licences – the
  owner's decision.
A decoder parses hostile input inside the app's cell; an unreviewed one is not put into the system.

### "Open…" (board MediaEmpty, 2026-12-24, finding on the device)

The empty window only said to open a file from "Files" – started from the overview it was a dead end. Now the
empty window, and one whose file cannot be played, has the button "Open…"; Ctrl+O asks at any time (`media.open`).
Both ask the launcher's picker (`launcher.pick`, purpose File), which opens in the folder of the file that plays.
The picker hands the file over open, with its name and without its place: it plays at once, and a thread looks for
it among the app's own places by device and inode (`ultar_place::locate`, shared with the editor; at most 50 000
entries, no link followed). When it lies there, its folder becomes the list and the subtitle files beside it can be
chosen, as if it had been opened in "Files"; when it does not, it plays alone and no list can be saved. Without a
bus there is no button and the window says where files come from. Board: draft of wave 4, the owner's approval is
pending (`design/entwuerfe/medien.py`).

### Continue on another device (OFFEN-PLAN 6.4, 2026-12-25)

`continued.rs` tells the device mesh what plays: name, file and second, `files://media-music/a.mp3#t=83` (a file from
the picker that lies in none of the app's places: `files:///#t=83`). While it plays the address also says when that
second was reached (`&since=<unix time>`), and the other device counts on from there – so the mesh hears only of a
start, a pause, a jump and the next file, not of every second. With a longer gap than 12 hours, a clock that is behind
or a place past the end the second itself counts. A window started with such an address moves there as soon as the file
plays. The file is offered to the launcher, the next song of the folder too, although nobody chose it one by one: the
app says where it lies and holds it open (`file-picker.md`, "Offering takes two more cases").

### Boards MediaVideo and MediaMusic (UI-9, 2026-12-21)

- **Volume of the app** (`app_more.rs`, `ultar-playback` `gain.rs`): a slider 0–100 % and Mute (key M)
  scale the samples of the app's own stream before they reach the sound server (`Player::set_volume`,
  `set_muted`); the system volume stays on top. Kept from file to file.
- **Subtitle tracks:** the menu "Subtitles" lists "No subtitles", every file beside the video (`.srt`,
  `.vtt`, `.ass`, `.ssa`) and every text track inside an MP4 or Matroska/WebM file (`files::SubTrack`); the first is shown.
  "Add a subtitle file…" asks the system picker (`launcher.pick`, purpose File; the bus rule lets
  `app.media` call it; `app_list.rs`); a file that cannot be read is named under the menu.
- **Full screen** (button, F, Esc): the binary asks the compositor with `SetState { Fullscreen }`.
- **Play list** (`playlist.rs`): shown below the player; "This folder" or a saved list; random order
  plays every file once per round; repeat off / the list / this file; an entry dragged onto
  another one moves there; "Save list" asks the list's name ("List N" proposed) and writes
  `NAME.m3u8` beside the music under a free name. A saved list names files of its own folder and of folders below it
  (`Album/song.mp3`, also with `\` and `./` as other players write them; no `..`, no absolute path, nothing hidden; at
  most 5000 names); names of files that are not there are left out.

## Verification

- "Continue on another device": `tests/continue_at.rs` (starts at the second, what is told and offered while it plays,
  is paused and goes on to the next song; launcher and mesh are stand-ins on a real broker) and a unit test of the place.
- 2026-12-24 ("Open…"): `cargo test --locked -p ultar-media --test open` (5: button of the empty window and Ctrl+O
  against a stand-in for the launcher on a real broker, the folder and the subtitles follow, a file from elsewhere plays
  alone, cancelling changes nothing, without a launcher no button, button inside the window in ar/de/en on a phone and
  wide); counter-checks (7) red: button without a picker, no button, no Ctrl+O, folder not looked for, subtitles beside
  it missing, list saved without a folder, picker not in the folder. On the device: not yet run.
- 2026-12-21 (OFFEN 9.7c): subtitle files `.srt`, `.vtt`, `.ass`/`.ssa` beside the video (first found in that order; `subtitles::parse_named`, `parse_ass`), else the first timed text track (`tx3g`) of an MP4/M4V/MOV file (`ultar_playback::text::mp4_tracks`: samples over 16 KiB, more than 4 MiB or 20 000 lines and fragmented tracks are not read). Tests: `subtitles` unit tests (WebVTT, ASS incl. drawings and hostile input), `ultar-playback` `text::tests`, `tests/window.rs` `a_video_without_a_file_beside_it_shows_its_own_text_track_and_a_vtt_file_wins`; fixture `fixtures::mp4_file_with_text`. Not read: subtitles inside MKV/WebM.

- `cargo test --locked -p ultar-playback` (24 tests, green on 2026-12-10: clock, sink, WAV → 48 kHz, an Ogg
  Opus file built in the test decodes to the exact number of samples, moving in sound and video, file and
memory sources, player: play/pause/end/replay, moving while paused and after the end, playing from a
  file on the disk, failures named; `avi_tests.rs` (6): recordings written by the camera's own recorder
  (`ultar_mjpeg::avi::Recorder` through `fixtures::camera_avi`) give their pictures in time and in
  colour, moving is exact, without index / cut / never finished they play what is there, damaged
  ones are `NoVideo`/`Damaged`/`Codec("XVID")`, 300 damaged files never panic, the player plays one
  and names a cut one), `-p ultar-place` (2), `-p ultar-media` (12: endings, fitting, subtitles, the
window on a real folder: play, pause, slider, jumps, keys in en/ar, the next file after a song, a
video's pictures on the screen, a camera video (`a_video_of_the_camera_plays_and_a_damaged_one_says_so`:
picture colour at 2 s in the window, length, slider, back, end, a cut one says it cannot be played;
counter-check: without the AVI reader red), what cannot be played, links, layout on a phone in ar/de
and wide),
`-p ultar-web --lib media` / `reader` (the browser on the shared player; not run on 2026-12-10). Pictures:
`ULTAR_MEDIA_SHOTS=<dir>`.
- 2026-12-21 (Linux, server 192.168.10.163, branch `offen/ent1-entscheidungen`): `-p ultar-playback`
  `avi_sound.rs` (`the_cameras_sound_is_found_and_read_in_order`, `a_silent_recording_or_a_cut_file_has_no_sound`)
  and `audio.rs` (`the_sound_of_a_camera_video_is_played`: a recording of the camera's own recorder with
  sound gives the tone it was given, at 48 kHz stereo; counter-check: before `avi_sound.rs` the stream
  had no sound; `the_sound_goes_on_where_it_is_moved_to`). Not heard: no sound server in the test.
- 2026-12-23 (branch `offen/prod-apps2`, Linux, server1): `ultar-playback` `mkv_tests.rs`, `video_tests.rs` with files of
  x264 (`src/testdata/bframes.mp4`, `bframes.mkv`; every picture brighter than the one before, so a wrong order is seen),
  `vp9.webm` is named and refused; `ultar-media` `tests/boards.rs` (text track of an MKV, list with files of subfolders).
- With the real sound server and an emulated card: `apps-funktion.sh`, part `ton` (QEMU/KVM 2026-12-24).
- Not run in the crate's own tests: with a real sound server (the tests have none: the sound is decoded and timed, not
heard), on the Ultar kernel or a device, the image build with the app, real-world files (long films,
variable frame rate, B-frames in bulk, a real camera recording of minutes at 720p – the decoding
speed of `zune-jpeg` there is not measured), A/V sync by ear.
- Opus has not been heard on a device; the crate is young (0.1) – listen to real files before relying on it.

## Open

- see OFFEN-PLAN 9.7a – start `media` on the device.
- see OFFEN-PLAN 9.7b – VP9, AV1, H.265.
- see OFFEN-PLAN 9.7c – subtitles, rest.
- see OFFEN-PLAN 9.7d – play list, rest.
