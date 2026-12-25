//! `capget` and `capset`: the capabilities of Linux. This kernel has none. What a process may do is said by its rights
//! (`isolation/rights.rs`), its ids and its view, so the honest answer is "none" for every process, root's too, and
//! nobody can take one. A program that asks first – glycin's picture loaders, container tools – then goes the way it
//! has for everybody who is not root; until 25.12.2026 it heard that the kernel did not know the call.

use super::*;

/// The three layouts of `struct __user_cap_data_struct`: one group of 32 capabilities, or two.
const V1: u32 = 0x1998_0330;
const V2: u32 = 0x2007_1026;
const V3: u32 = 0x2008_0522;
/// Effective, permitted, inheritable: 32 bits each.
const GROUP: usize = 12;

/// The bytes that follow the header's layout, and the process it names. An unknown layout is answered with the one the
/// kernel likes best (`EINVAL`).
fn header(at: u64) -> Result<(usize, i32), i64> {
    let raw = get(at, 8).ok_or(-EFAULT)?;
    let word = |i: usize| crate::le::u32_at(&raw, i).ok_or(-EFAULT);
    let groups = match word(0)? {
        V1 => 1,
        V2 | V3 => 2,
        _ if put(at, &V3.to_le_bytes()) => return Err(-EINVAL),
        _ => return Err(-EFAULT),
    };
    Ok((groups * GROUP, word(4)? as i32))
}

pub(super) fn sys_capget(head: u64, data: u64) -> i64 {
    let (len, pid) = match header(head) {
        // (how a program finds out the layout)
        Err(e) if data == 0 && e == -EINVAL => return 0,
        Ok(_) if data == 0 => return 0,
        Err(e) => return e,
        Ok(h) => h,
    };
    if pid < 0 {
        return -EINVAL;
    }
    let known = with(|p| p.link.ns().global(pid as u64)).flatten();
    if pid != 0 && !known.is_some_and(|id| PROCS.lock().iter().any(|p| p.pid == id)) {
        return -ESRCH;
    }
    if put(data, &[0; 2 * GROUP][..len]) { 0 } else { -EFAULT }
}

pub(super) fn sys_capset(head: u64, data: u64) -> i64 {
    let (len, pid) = match header(head) {
        Err(e) => return e,
        Ok(h) => h,
    };
    if pid != 0 && Some(pid as i64) != with(|p| shown(p, p.pid)) {
        return -EPERM;
    }
    match get(data, len) {
        None => -EFAULT,
        Some(asked) if asked.iter().all(|b| *b == 0) => 0,
        Some(_) => -EPERM,
    }
}
