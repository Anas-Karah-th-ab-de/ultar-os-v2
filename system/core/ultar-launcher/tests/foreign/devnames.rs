//! What Linux programs look for in `/dev` beside the nodes: their own streams by name and a place for
//! shared memory.

use super::line;

/// For the script that looks around in the app's cell.
pub const PROBE: &str = r#"streams="$(echo eins | cat /dev/stdin) $(echo zwei | cat /dev/fd/0)"
r dev-streams "$streams $(sh -c 'echo drei >/dev/stdout') $(sh -c 'echo vier >/dev/stderr' 2>&1)"
if echo x >/dev/shm/ultar-shm && [ -s /tmp/ultar-shm ]; then r dev-shm ok; else r dev-shm FAIL; fi
"#;

/// Reading from a pipe by name (`… | tail`), writing to it, and shared memory in the cell's own `/tmp`.
pub fn check(probe: &str) {
    assert_eq!(line(probe, "dev-streams"), "eins zwei drei vier");
    assert_eq!(line(probe, "dev-shm"), "ok");
}
