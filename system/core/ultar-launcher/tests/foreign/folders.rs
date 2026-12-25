//! A folder of the person for an app from another system, end to end (OFFEN-PLAN 2.20): only the
//! granted one is in the cell, reading and writing reach the person's files with the files' group,
//! nothing runs from there, and taken back it is gone at the next start.

use super::{line, wait_file};
use crate::common::{World, WAIT};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use ultar_bus::messages::foreign::Choices;

/// The person's files group of the test.
const GROUP: u32 = 836;
/// The launcher's configuration before its sections.
pub const CONFIG: &str = "areas_group = 836\n";
/// What the stand-in for the bridge looks at.
pub const PROBE: &str = r#"r areas "$(ls /areas 2>/dev/null | tr '\n' ' ')"
r areas-read "$(cat /areas/documents/letter.txt 2>/dev/null)"
if echo "from the app" >/areas/documents/from-app.txt 2>/dev/null; then r areas-write ok; else r areas-write no; fi
if echo x >/areas/downloads/x 2>/dev/null; then r areas-other FAIL; else r areas-other hidden; fi
cp /usr/bin/id /areas/documents/id 2>/dev/null && chmod 755 /areas/documents/id 2>/dev/null
if /areas/documents/id >/dev/null 2>&1; then r areas-exec FAIL; else r areas-exec refused; fi
rm -f /areas/documents/id"#;

/// The person's folders.
pub fn prepare(world: &World) {
    for name in ["documents", "downloads"] {
        let dir = world.path(&format!("areas/{name}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::chown(&dir, None, Some(GROUP)).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o2770)).unwrap();
    }
    let letter = world.path("areas/documents/letter.txt");
    std::fs::write(&letter, "dear reader").unwrap();
    std::fs::set_permissions(&letter, std::fs::Permissions::from_mode(0o660)).unwrap();
}

/// The launcher's `[paths]` for them.
pub fn paths(world: &World) -> String {
    format!("areas_root = \"{}\"\n", world.path("areas").display())
}

/// "Documents" or nothing.
pub fn choices(documents: bool) -> Choices {
    let folders = documents.then(|| "documents".to_owned());
    Choices {
        folders: folders.into_iter().collect(),
        ..Choices::default()
    }
}

/// Starts the app `id` with `start` and checks what its cell shows of the folders.
pub fn check(world: &World, id: &str, granted: bool, start: impl FnOnce()) {
    let probe = world.path(&format!("appdata/{id}/probe.txt"));
    let _ = std::fs::remove_file(&probe);
    let made = world.path("areas/documents/from-app.txt");
    let _ = std::fs::remove_file(&made);
    start();
    let probe = wait_file(&probe, "end ok", WAIT);
    assert_eq!(line(&probe, "areas-other"), "hidden", "{probe}");
    assert_eq!(line(&probe, "areas-exec"), "refused", "{probe}");
    if !granted {
        assert_eq!(line(&probe, "areas").trim(), "", "{probe}");
        assert_eq!(line(&probe, "areas-write"), "no", "{probe}");
        assert!(!made.exists());
        return;
    }
    assert_eq!(line(&probe, "areas").trim(), "documents", "{probe}");
    assert_eq!(line(&probe, "areas-read"), "dear reader", "{probe}");
    assert_eq!(line(&probe, "areas-write"), "ok", "{probe}");
    // the person's other apps can work on what this one made
    assert_eq!(std::fs::read_to_string(&made).unwrap(), "from the app\n");
    let meta = made.metadata().unwrap();
    assert_eq!(
        (meta.gid(), meta.mode() & 0o777),
        (GROUP, 0o660),
        "{meta:?}"
    );
}
