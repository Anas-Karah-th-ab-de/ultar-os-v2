//! Kernprotokoll im Speicher (Ringpuffer, 64 KB) – für `protokoll` in der Kern-Konsole und die Werkstatt.

const N: usize = 64 * 1024;
static mut BUF: [u8; N] = [0; N];
static mut POS: usize = 0;
static mut WRAPPED: bool = false;
/// Bytes recorded since the start (the ring keeps the last [`N`]): a position in the log for [`auszug`].
static mut TOTAL: u64 = 0;

pub fn record(s: &str) {
    unsafe {
        TOTAL += s.len() as u64;
        for &b in s.as_bytes() {
            BUF[POS] = b;
            POS += 1;
            if POS == N {
                POS = 0;
                WRAPPED = true;
            }
        }
    }
}

/// Inhalt in zeitlicher Reihenfolge an `f` übergeben
pub fn dump(mut f: impl FnMut(&[u8])) {
    unsafe {
        let buf = &*core::ptr::addr_of!(BUF);
        if WRAPPED {
            f(&buf[POS..]);
        }
        f(&buf[..POS]);
    }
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
