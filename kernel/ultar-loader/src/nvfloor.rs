//! Binds the TPM anchor of the rollback floor (`ultar_loader::anchor`, `ultar_loader::tpm`) and the
//! rescue floor (`ultar_loader::rescue`) to the firmware: reads the variable and the TPM indices,
//! carries out the plan of `anchor::decide`, raises both halves at a confirmed start and prints what
//! it did (`ultar_loader::msg_anker`). Every decision is in the library; here are only the calls.

use crate::firmware::{self, Tcg2};
use crate::uefi::{self, FileError, Handle, Pages};
use ultar_loader::anchor::{self, Action, Index, Note, Provision, Raise, Step, Tpm, Var};
use ultar_loader::floor::{self, Floor};
use ultar_loader::image::{self as img, ImageError};
use ultar_loader::msg_anker::{self, Line};
use ultar_loader::rescue::{self, State};
use ultar_loader::sig;
use ultar_loader::tpm::{self, Kind, Seen, BASE, COUNTER};
use ultar_slots::layout::KERNEL_IMAGE_MAX_BYTES;
use ultar_verity::kernsig::{Role, Signed, TRAILER_LEN};

/// The TPM indices of the floor, as they stand in this start.
pub struct Anchor {
    tcg: *mut Tcg2,
    counter: u64,
    base: u64,
}

/// A TPM step that failed and the response code (0: no answer).
#[derive(Clone, Copy)]
struct Failed {
    step: &'static str,
    rc: u32,
}

fn say(line: Line, value: &str) {
    let mut buf = [0u8; 512];
    uefi::print(msg_anker::line(line, value, &mut buf));
}

fn say_number(line: Line, n: u64) {
    let mut digits = [0u8; 20];
    say(line, floor::decimal(n, &mut digits));
}

/// The line for a failed TPM step: `<step> 0x<rc>`.
fn say_failed(f: Failed) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut text = [0u8; 40];
    let step = f.step.as_bytes();
    let n = step.len().min(26);
    text[..n].copy_from_slice(&step[..n]);
    text[n..n + 3].copy_from_slice(b" 0x");
    for i in 0..8 {
        text[n + 3 + i] = HEX[((f.rc >> (28 - 4 * i)) & 15) as usize];
    }
    say(
        Line::TpmError,
        core::str::from_utf8(&text[..n + 11]).unwrap_or("tpm"),
    );
}

/// Sends `cmd`; `Ok` when the TPM reports success.
fn command(tcg: *mut Tcg2, cmd: tpm::Command, step: &'static str) -> Result<(), Failed> {
    let mut out = [0u8; 256];
    let answer = firmware::submit(tcg, cmd.bytes(), &mut out).ok_or(Failed { step, rc: 0 })?;
    tpm::ok(answer).map_err(|e| failed(step, e))
}

fn failed(step: &'static str, e: tpm::Fail) -> Failed {
    let rc = match e {
        tpm::Fail::Rc(rc) => rc,
        tpm::Fail::Malformed => 0,
    };
    Failed { step, rc }
}

/// The 8 bytes of `index`.
fn read_value(tcg: *mut Tcg2, index: u32) -> Result<u64, Failed> {
    let mut out = [0u8; 256];
    let step = "nv-read";
    let answer =
        firmware::submit(tcg, tpm::read(index).bytes(), &mut out).ok_or(Failed { step, rc: 0 })?;
    tpm::parse_read(answer).map_err(|e| failed(step, e))
}

/// What the TPM holds at `index`.
fn read_index(tcg: *mut Tcg2, index: u32, kind: Kind) -> Result<Index, Failed> {
    let mut out = [0u8; 256];
    let step = "nv-read-public";
    let answer = firmware::submit(tcg, tpm::read_public(index).bytes(), &mut out)
        .ok_or(Failed { step, rc: 0 })?;
    let public = tpm::parse_read_public(answer, index).map_err(|e| failed(step, e))?;
    match tpm::classify(kind, public) {
        Seen::State(state) => Ok(state),
        Seen::ReadValue => read_value(tcg, index).map(Index::Value),
    }
}

/// Creates, repairs or replaces the indices as `p` says.
fn provision(tcg: *mut Tcg2, p: Provision) -> Result<Anchor, Failed> {
    let (mut counter, mut base) = (0, 0);
    for step in p.steps() {
        match step {
            Step::UndefineCounter => command(tcg, tpm::undefine(COUNTER), "nv-undefine")?,
            Step::UndefineBase => command(tcg, tpm::undefine(BASE), "nv-undefine")?,
            Step::DefineCounter => {
                command(tcg, tpm::define(COUNTER, tpm::COUNTER_ATTRS), "nv-define")?;
            }
            Step::Increment => command(tcg, tpm::increment(COUNTER), "nv-increment")?,
            Step::DefineBase => command(tcg, tpm::define(BASE, tpm::BASE_ATTRS), "nv-define")?,
            Step::WriteBase => {
                counter = read_value(tcg, COUNTER)?;
                base = counter.wrapping_sub(p.floor);
                command(tcg, tpm::write(BASE, base), "nv-write")?;
            }
            Step::LockBase => command(tcg, tpm::write_lock(BASE), "nv-write-lock")?,
        }
    }
    Ok(Anchor { tcg, counter, base })
}

impl Anchor {
    /// Brings the TPM's floor to `target` (`anchor::raise`); `stored`: the variable holds it already.
    pub fn raise(&mut self, target: u64, stored: bool) {
        let n = match anchor::raise(self.counter, self.base, target, stored) {
            Raise::Nothing => return,
            Raise::Increment(n) => n,
            Raise::Anew(p) => {
                match provision(self.tcg, p) {
                    Ok(a) => {
                        *self = a;
                        say_number(Line::Anchored, target);
                    }
                    Err(f) => say_failed(f),
                }
                return;
            }
        };
        for _ in 0..n {
            if let Err(f) = command(self.tcg, tpm::increment(COUNTER), "nv-increment") {
                say_failed(f);
                break;
            }
        }
        match read_value(self.tcg, COUNTER) {
            Ok(c) => self.counter = c,
            Err(f) => return say_failed(f),
        }
        if self.counter.wrapping_sub(self.base) < target {
            say_number(Line::Behind, target);
        }
    }
}

/// The floor of this start from the variable and the TPM (`anchor::decide`), with the plan carried
/// out: the variable written first, then the TPM. `buf`: room for the variable.
pub fn start(buf: &mut [u8]) -> (Floor, Option<Anchor>) {
    let found = firmware::read_floor(buf);
    let tcg = firmware::tcg2();
    let mut error = None;
    let state = match tcg {
        None => Tpm::Absent,
        Some(t) => match (
            read_index(t, COUNTER, Kind::Counter),
            read_index(t, BASE, Kind::Base),
        ) {
            (Ok(counter), Ok(base)) => Tpm::Found { counter, base },
            (Err(f), _) | (_, Err(f)) => {
                error = Some(f);
                Tpm::Error
            }
        },
    };
    let plan = anchor::decide(Var::of(found), state);
    match (plan.note, error) {
        (Note::NoTpm, _) => say(Line::NoTpm, ""),
        (Note::TpmError, Some(f)) => say_failed(f),
        (Note::Restored(v), _) => say_number(Line::Restored, v),
        (Note::Damaged, _) => say(Line::Damaged, ""),
        _ => {}
    }
    let var_ok = plan.write_var.is_none_or(firmware::write_floor);
    let (Some(tcg), Tpm::Found { counter, base }) = (tcg, state) else {
        return (plan.floor, None);
    };
    let anchor = match (plan.action, counter, base) {
        (Action::Provision(p), _, _) if var_ok => match provision(tcg, p) {
            Ok(a) => {
                say_number(Line::Anchored, p.floor);
                Some(a)
            }
            Err(f) => {
                say_failed(f);
                None
            }
        },
        (Action::None | Action::Raise(_), Index::Value(c), Index::Value(b)) => Some(Anchor {
            tcg,
            counter: c,
            base: b,
        }),
        _ => None,
    };
    let mut anchor = anchor;
    if let (Action::Raise(target), Some(a)) = (plan.action, anchor.as_mut()) {
        a.raise(target, true);
    }
    (plan.floor, anchor)
}

/// The signature check of a rescue image read into `bytes` (`len` bytes of file).
pub fn check_rescue(bytes: &[u8], len: usize) -> Result<Signed, ImageError> {
    img::extent(bytes, len as u64, 1)
        .and_then(|ext| img::check(bytes, ext, Role::Rescue, sig::keys().as_slice()))
}

/// May a rescue image of `version` start (its own floor, `ultar_loader::rescue`)?
pub fn rescue_admit(version: u64) -> Result<(), ImageError> {
    rescue::admit(firmware::read_rescue_floor(), version)
}

/// At a confirmed start: if the rescue image `path` on `esp` changed since it was looked at last,
/// it is read and checked, and the rescue floor rises to its signed version (if higher).
pub fn rescue_look(esp: Handle, path: &str) {
    let state = firmware::read_rescue_floor();
    if state == State::Unreadable {
        return;
    }
    let Some(mut ends) = Pages::new(2 * rescue::END) else {
        return;
    };
    let (head, tail) = ends.bytes()[..2 * rescue::END].split_at_mut(rescue::END);
    let Ok((size, n)) = uefi::read_ends(esp, path, head, tail) else {
        return;
    };
    let print = rescue::fingerprint(size, &head[..n], &tail[..n]);
    drop(ends);
    if !rescue::needs_check(state, size, &print) {
        return;
    }
    let max = KERNEL_IMAGE_MAX_BYTES as usize + TRAILER_LEN;
    let signed = match uefi::read_file(esp, path, max) {
        Ok((mut pages, len)) => check_rescue(&pages.bytes()[..len], len)
            .ok()
            .map(|s| s.version),
        // too large to be a rescue image: it can never start
        Err(FileError::Unusable) if size > max as u64 => None,
        Err(_) => return,
    };
    let old = match state {
        State::Known(Some(r)) => r.version,
        _ => 0,
    };
    if let Some(record) = rescue::after_check(state, size, print, signed) {
        if firmware::write_rescue_floor(&record) && record.version > old {
            say_number(Line::RescueRaised, record.version);
        }
    }
}
