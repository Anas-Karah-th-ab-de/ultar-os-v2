//! `ultar-unlock` – the graphical unlock screen at start (see the crate documentation).
//! Exit status: 0 opened (or nothing to open), 1 failed, 3 no display (text console instead).

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::process::ExitCode;
use std::time::Duration;
use ultar_compositor::keymap::Layout;
use ultar_hal::{Display, DisplayId, FrameView, Input, InputEventKind, KeyState, PixelFormat};
use ultar_hal_gfx::evdev::Evdev;
use ultar_hal_gfx::fbdev::FbDev;
use ultar_hal_system::crypt;
use ultar_unlock::keys::{layout_of, Action, Typed};
use ultar_unlock::{render, scale_for, Phase, Screen, NO_DISPLAY};

/// Pause between two looks at the input devices.
const TICK: Duration = Duration::from_millis(15);
/// How long a failure stays on the screen before the text console takes over.
const FAILURE_SHOWN: Duration = Duration::from_secs(5);

fn reader(f: &File) -> impl FnMut(u64, &mut [u8]) -> Result<(), ultar_luks::Error> + '_ {
    move |at, buf| f.read_exact_at(buf, at).map_err(ultar_luks::Error::from)
}

fn show(fb: &FbDev, screen: &Screen) -> Result<(), String> {
    let g = fb.geometry();
    let canvas = render(screen, (g.width, g.height), scale_for(g.width))?;
    let size = ultar_hal::Size {
        width: g.width,
        height: g.height,
    };
    let frame = FrameView::new(size, g.width * 4, PixelFormat::Xrgb8888, canvas.data())
        .map_err(|e| format!("{e:?}"))?;
    fb.present(DisplayId(0), &frame, &[])
        .map_err(|e| format!("{e:?}"))
}

fn hex(key: &[u8]) -> zeroize::Zeroizing<String> {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = zeroize::Zeroizing::new(String::with_capacity(key.len() * 2));
    for b in key {
        s.push(char::from(D[usize::from(b >> 4)]));
        s.push(char::from(D[usize::from(b & 15)]));
    }
    s
}

/// Tries every candidate text of the strokes (a recovery key also without its dashes); the data
/// offset and master key when one opened the data (already handed to the kernel).
fn try_open(
    header: &File,
    typed: &Typed,
    first: Layout,
) -> Result<Option<(u64, ultar_luks::Key)>, String> {
    for cand in typed.candidates(first) {
        for pass in crypt::recovery_forms(&cand) {
            match ultar_luks::open(&mut reader(header), pass.as_bytes()) {
                Ok(o) => {
                    crypt::hand_key(o.offset, &hex(&o.key[..])).map_err(|e| e.to_string())?;
                    return Ok(Some((o.offset, o.key)));
                }
                Err(ultar_luks::Error::Passphrase) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    Ok(None)
}

fn submit(
    fb: &FbDev,
    screen: &mut Screen,
    typed: &mut Typed,
    header: &File,
    first: Layout,
) -> Result<Option<(u64, ultar_luks::Key)>, String> {
    screen.phase = Phase::Checking;
    show(fb, screen)?;
    let opened = try_open(header, typed, first);
    typed.clear();
    screen.typed = 0;
    match opened {
        Ok(Some(k)) => {
            screen.phase = Phase::Done;
            show(fb, screen)?;
            Ok(Some(k))
        }
        Ok(None) => {
            screen.phase = Phase::Wrong;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// The digits of the strokes (in whichever layout gives digits only).
fn pin_of(typed: &Typed, first: Layout) -> Option<zeroize::Zeroizing<String>> {
    typed
        .candidates(first)
        .into_iter()
        .find(|t| t.chars().all(|c| c.is_ascii_digit()))
}

/// VS-1: a new PIN, twice; written as the enrolment record for the loader (sealed at the next start).
fn new_pin(
    fb: &FbDev,
    input: &Evdev,
    screen: &mut Screen,
    first: Layout,
    offset: u64,
    key: &ultar_luks::Key,
) -> Result<(), String> {
    let mut typed = Typed::default();
    let mut pin: Option<zeroize::Zeroizing<String>> = None;
    screen.phase = Phase::NewPin {
        second: false,
        problem: None,
    };
    show(fb, screen)?;
    loop {
        std::thread::sleep(TICK);
        let mut changed = false;
        for ev in input.poll(0).map_err(|e| format!("{e:?}"))? {
            let InputEventKind::Key { code, state } = ev.kind else {
                continue;
            };
            match typed.key(code, state != KeyState::Released) {
                Action::None => {}
                Action::Changed => {
                    screen.typed = typed.len();
                    screen.caps = typed.caps();
                    changed = true;
                }
                Action::Submit => {
                    let now = pin_of(&typed, first);
                    typed.clear();
                    screen.typed = 0;
                    changed = true;
                    let ok = now
                        .as_ref()
                        .is_some_and(|p| ultar_slots::seal::pin_ok(p.as_bytes()));
                    match (pin.take(), now) {
                        (None, Some(p)) if ok => {
                            pin = Some(p);
                            screen.phase = Phase::NewPin {
                                second: true,
                                problem: None,
                            };
                        }
                        (None, _) => {
                            screen.phase = Phase::NewPin {
                                second: false,
                                problem: Some("unlock.pin.short"),
                            };
                        }
                        (Some(a), Some(b)) if *a == *b => {
                            crypt::write_enrol(a.as_bytes(), offset, key)
                                .map_err(|e| format!("PIN: {e}"))?;
                            screen.phase = Phase::Done;
                            show(fb, screen)?;
                            return Ok(());
                        }
                        (Some(_), _) => {
                            screen.phase = Phase::NewPin {
                                second: false,
                                problem: Some("unlock.pin.differ"),
                            };
                        }
                    }
                }
            }
        }
        if changed {
            show(fb, screen)?;
        }
    }
}

fn run(
    fb: &FbDev,
    input: &Evdev,
    header: &File,
    screen: &mut Screen,
    first: Layout,
) -> Result<(), String> {
    let mut typed = Typed::default();
    show(fb, screen)?;
    loop {
        std::thread::sleep(TICK);
        let mut changed = false;
        for ev in input.poll(0).map_err(|e| format!("{e:?}"))? {
            let InputEventKind::Key { code, state } = ev.kind else {
                continue;
            };
            match typed.key(code, state != KeyState::Released) {
                Action::None => {}
                Action::Changed => {
                    screen.typed = typed.len();
                    screen.caps = typed.caps();
                    screen.phase = Phase::Typing;
                    changed = true;
                }
                Action::Submit if !typed.is_empty() => {
                    if let Some((offset, key)) = submit(fb, screen, &mut typed, header, first)? {
                        if crypt::needs_reseal() {
                            new_pin(fb, input, screen, first, offset, &key)?;
                        }
                        return Ok(());
                    }
                    changed = true;
                }
                Action::Submit => {}
            }
        }
        if changed {
            show(fb, screen)?;
        }
    }
}

fn main() -> ExitCode {
    if !crypt::locked() {
        return ExitCode::SUCCESS;
    }
    let header = match crypt::open_header() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("ultar-unlock: {}: {e}", crypt::DATA_NODE);
            return ExitCode::FAILURE;
        }
    };
    let info = ultar_luks::start_info(&mut reader(&header))
        .ok()
        .flatten()
        .unwrap_or_default();
    let lang = ultar_i18n::Lang::parse(&info.lang).unwrap_or_default();
    let first = layout_of(&info.keyboard);
    let (Ok(fb), Ok(input)) = (FbDev::open(None), Evdev::open_all()) else {
        eprintln!("ultar-unlock: no framebuffer or no input devices: the text console asks");
        return ExitCode::from(NO_DISPLAY);
    };
    let mut screen = Screen::new(lang);
    // while the input devices are open the kernel hands keys only to them, never to the
    // console's line buffer (kernel eingabe.rs: raw mode): the strokes stay in this process
    let result = run(&fb, &input, &header, &mut screen, first);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-unlock: {e}");
            screen.phase = Phase::Failed(e);
            let _ = show(&fb, &screen);
            std::thread::sleep(FAILURE_SHOWN);
            ExitCode::FAILURE
        }
    }
}
