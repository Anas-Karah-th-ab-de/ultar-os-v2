//! Text on the firmware's console, before the kernel has a screen of its own.

use super::SystemTable;

/// Text on the firmware's console.
///
/// # Safety
/// `st` is the system table the firmware gave, before ExitBootServices (ConOut is valid then).
// SAFETY: (contract) see `# Safety`; `pieces` hands out NUL-terminated strings.
pub unsafe fn print(st: *mut SystemTable, s: &str) {
    let out = (*st).con_out;
    if out.is_null() {
        return;
    }
    // a line whose letters the firmware's font does not have (Arabic on the Beelink: a row of boxes) is left out
    let can = |line: &str| pieces(line, |p| ((*out).test_string)(out, p) == 0);
    ultar_slots::console::drawable(s, &can, &mut |line| {
        pieces(line, |p| {
            ((*out).output_string)(out, p);
            true
        });
    });
}

/// `s` as NUL-terminated UTF-16 pieces (line end: CR LF) for `each`, until one returns `false`.
fn pieces(s: &str, each: impl Fn(*const u16) -> bool) -> bool {
    let mut buf = [0u16; 128];
    let mut i = 0;
    for c in s.encode_utf16() {
        if c == b'\n' as u16 {
            buf[i] = b'\r' as u16;
            i += 1;
        }
        buf[i] = c;
        i += 1;
        if i >= buf.len() - 3 {
            buf[i] = 0;
            if !each(buf.as_ptr()) {
                return false;
            }
            i = 0;
        }
    }
    buf[i] = 0;
    i == 0 || each(buf.as_ptr())
}
