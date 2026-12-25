//! Kernprotokoll im Speicher (Ringpuffer, 64 KB) – für `protokoll` in der Kern-Konsole und die Werkstatt.

const N: usize = 64 * 1024;
/// Bytes the ring keeps (the most [`dump`] hands over).
pub const GROESSE: usize = N;
static mut BUF: [u8; N] = [0; N];
static mut POS: usize = 0;
static mut WRAPPED: bool = false;
/// Bytes recorded since the start (the ring keeps the last [`N`]): a position in the log for [`auszug`].
static mut TOTAL: u64 = 0;

/// Callers hold the console lock (`console.rs`, `Out`/`UserOut::write_str`): the only writers.
pub fn record(s: &str) {
    // SAFETY: under the console lock no other core reads or writes the ring (`dump` takes it too,
    // `auszug` runs with the other cores halted); `POS < N` before each store (reset at `N`).
    unsafe {
        TOTAL += s.len() as u64;
        for &b in s.as_bytes() {
            // a NUL from a device or firmware string (names padded with zeros) ended every C reader of
            // `/proc/ultar/protokoll` there: the rest of the log was invisible to it (HW-3 E2). NUL is
            // never part of a longer UTF-8 sequence, so the replacement keeps the text valid.
            BUF[POS] = if b == 0 { b'?' } else { b };
            POS += 1;
            if POS == N {
                POS = 0;
                WRAPPED = true;
            }
        }
    }
    // a line is done: whoever waits for the log looks (`ofile/made.rs`); atomics only, no lock
    if s.as_bytes().contains(&b'\n') {
        crate::waitkey::Key::LOG.changed(crate::kernspeed::Src::Log);
    }
}

/// Inhalt in zeitlicher Reihenfolge an `f` übergeben
pub fn dump(mut f: impl FnMut(&[u8])) {
    crate::console::unter_sperre(|| {
        // SAFETY: the console lock keeps every other core's `record` out while `buf` is borrowed; the
        // callers' `f` only copies the bytes and never prints, so this core does not write it either.
        unsafe {
            let buf = &*core::ptr::addr_of!(BUF);
            if WRAPPED {
                f(&buf[POS..]);
            }
            f(&buf[..POS]);
        }
    })
}

/// All of the log, oldest first, as text for `/proc/ultar/protokoll` (a byte that is none is shown as `?`).
/// `None`: no memory for it.
pub fn text() -> Option<alloc::vec::Vec<u8>> {
    let mut v = crate::mem::try_with_capacity(N)?;
    dump(|b| v.extend_from_slice(b));
    let mut at = 0;
    while let Err(e) = core::str::from_utf8(&v[at..]) {
        at += e.valid_up_to();
        v[at] = b'?';
    }
    Some(v)
}

/// Position of the next byte in the log (bytes recorded since the start).
pub fn stand() -> u64 {
    // SAFETY: a plain read of a counter only the console lock's holder changes.
    unsafe { *core::ptr::addr_of!(TOTAL) }
}

/// Copies the log bytes from position `from` up to `to` (at most `out.len()`, from the front) into
/// `out`, as far as the ring still holds them; the number of bytes copied. Without the heap: the
/// kernel stop (`panik.rs`) builds its record with it.
pub fn auszug(from: u64, to: u64, out: &mut [u8]) -> usize {
    // SAFETY: reads the ring as `dump` does; the kernel stop calls this with the other cores halted.
    unsafe {
        let total = *core::ptr::addr_of!(TOTAL);
        let buf = &*core::ptr::addr_of!(BUF);
        let from = from.max(total.saturating_sub(N as u64));
        let to = to.min(total);
        let n = (to.saturating_sub(from) as usize).min(out.len());
        for (i, o) in out[..n].iter_mut().enumerate() {
            *o = buf[((from + i as u64) % N as u64) as usize];
        }
        n
    }
}
