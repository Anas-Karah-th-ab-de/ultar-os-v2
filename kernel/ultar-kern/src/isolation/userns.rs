//! User namespaces (OFFEN-PLAN 3.18, P1.2; draft in `docs/archiv/integration/kernel-isolation.md`, "User
//! namespaces"): the id window (`cred.rs`) made general, not a new privilege path.
//!
//! * `unshare(CLONE_NEWUSER)`: only with the right `SET_ID`, only single-threaded, once per process, and
//!   only where the id window does not forbid id 0 inside (no window, or one with `root_in_cell`). Until
//!   the maps are written the ids stay as they are.
//! * `/proc/self/uid_map` and `gid_map`: written once, by the process itself, at most [`MAX_LINES`]
//!   lines `inside outside count`. Every outside range must lie in what the process may reach already –
//!   its own ids, or its id window. Mapping id 0 inside makes the window one with `root_in_cell`
//!   (`set*id(0)` inside a cell's own view, `NOBODY` outside – as for `ultar-foreign`'s cells). Other
//!   inside ids must equal their outside ids (no translation of ids is built: the kernel has one id space).
//! * `/proc/self/setgroups`: `deny` is accepted (and kept), `allow` after `deny` is refused.
//! * no capabilities inside: kernel rights stay per process and only shrink.
//!
//! What Linux does and this does not: inside ids other than 0 that differ from their outside ids, nested
//! namespaces, `setns` into a user namespace, `clone(CLONE_NEWUSER)` (EINVAL; `unshare` only). The parsing
//! and the rule are pure ([`parse`], [`check`]) and tested on the host (`tools/fuzz/kern`).

use alloc::string::String;
use alloc::vec::Vec;

/// Lines a map may have (Linux allows 340; a cell needs one or two).
pub const MAX_LINES: usize = 5;
const EINVAL: i64 = 22;
const EPERM: i64 = 1;

/// One line of a map: `inside outside count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub inside: u32,
    pub outside: u32,
    pub count: u32,
}

/// What a process's user namespace holds (`None` in `Isolation::userns`: the initial one).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserNs {
    pub uid: Option<Vec<Line>>,
    pub gid: Option<Vec<Line>>,
    pub setgroups_deny: bool,
}

/// Parses the text written to a map file.
pub fn parse(text: &str) -> Result<Vec<Line>, i64> {
    let mut out = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut w = l.split_ascii_whitespace().map(|x| x.parse::<u32>());
        let (Some(Ok(inside)), Some(Ok(outside)), Some(Ok(count)), None) = (w.next(), w.next(), w.next(), w.next()) else { return Err(-EINVAL) };
        if count == 0 || inside.checked_add(count - 1).is_none() || outside.checked_add(count - 1).is_none() || out.len() == MAX_LINES {
            return Err(-EINVAL);
        }
        out.push(Line { inside, outside, count });
    }
    if out.is_empty() {
        return Err(-EINVAL);
    }
    // inside ranges must not overlap (outside ones neither)
    for (i, a) in out.iter().enumerate() {
        for b in &out[i + 1..] {
            let over = |x: u32, n: u32, y: u32, m: u32| x <= y + (m - 1) && y <= x + (n - 1);
            if over(a.inside, a.count, b.inside, b.count) || over(a.outside, a.count, b.outside, b.count) {
                return Err(-EINVAL);
            }
        }
    }
    Ok(out)
}

/// The outside range `[lo, hi]` a map reaches and whether it maps id 0 inside, if every line keeps to
/// the rule: outside ids are the process's own (`own`) or inside its window (`window`, `None`: none);
/// inside ids other than 0 equal their outside ids; id 0 inside maps to exactly one outside id.
pub fn check(map: &[Line], own: &[u32], window: Option<(u32, u32)>) -> Result<(u32, u32, bool), i64> {
    let reach = |id: u32| own.contains(&id) || window.is_some_and(|(lo, hi)| lo <= id && id <= hi);
    let (mut lo, mut hi, mut root) = (u32::MAX, 0u32, false);
    for l in map {
        let last = l.outside + (l.count - 1);
        // every outside id of the line within reach (a long range: both ends and the window as a whole)
        let whole = window.is_some_and(|(a, b)| a <= l.outside && last <= b);
        if !(whole || (l.count == 1 && reach(l.outside))) {
            return Err(-EPERM);
        }
        if l.inside == 0 {
            if l.count != 1 {
                return Err(-EPERM);
            }
            root = true;
        } else if l.inside != l.outside {
            return Err(-EPERM);
        }
        lo = lo.min(l.outside);
        hi = hi.max(last);
    }
    Ok((lo, hi, root))
}

/// The text of a map file: the lines, or the identity map of the initial namespace.
pub fn text(map: Option<&[Line]>) -> String {
    match map {
        None => String::from("         0          0 4294967295\n"),
        Some(m) => m.iter().map(|l| alloc::format!("{:>10} {:>10} {:>10}\n", l.inside, l.outside, l.count)).collect(),
    }
}

/// Which file of `/proc/<pid>/` a path names: `uid_map`, `gid_map`, `setgroups`, with the pid part.
pub fn map_file(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/proc/")?;
    let (pid, file) = rest.split_once('/')?;
    matches!(file, "uid_map" | "gid_map" | "setgroups").then_some((pid, file))
}
