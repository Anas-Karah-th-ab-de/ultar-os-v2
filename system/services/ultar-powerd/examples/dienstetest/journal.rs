//! A line of the kernel reaches the log by itself: the kernel says that it wrote (`POLLPRI` on
//! `/proc/ultar/protokoll`), `ultar-logd` reads. Nobody asks the log service here: a question of
//! an administrator made it read, and until 2026-12-25 nothing else did after the start – lines of
//! the second second stood in the log 16 minutes later. Looked at are its files.

use crate::setup::Run;
use crate::wait;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

const LOG: &str = ultar_hal_linux::kernel::LOG_FILE;
/// Longest time until the line is in a file (the service gathers for one second).
const LATEST: Duration = Duration::from_secs(8);

/// Makes the kernel write a line: it names a program that it cannot load.
fn line(program: &Path) -> std::io::Result<()> {
    let mut broken = [0_u8; 64];
    broken[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1]);
    std::fs::write(program, broken)?;
    std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755))?;
    let _ = std::process::Command::new(program).status();
    Ok(())
}

fn holds(dir: &Path, text: &[u8]) -> bool {
    let Ok(files) = std::fs::read_dir(dir) else {
        return false;
    };
    files.flatten().any(|f| {
        let bytes = std::fs::read(f.path()).unwrap_or_default();
        bytes.windows(text.len()).any(|w| w == text)
    })
}

/// The check; on Linux there is no such file, and nothing to check.
pub fn check(run: &Run) -> Result<(), String> {
    if !Path::new(LOG).exists() {
        return Ok(());
    }
    let program = run.at("kernzeile");
    let name = program.display().to_string();
    line(&program).map_err(|e| format!("kernel line: {e}"))?;
    let begun = Instant::now();
    let logs = run.at("data/log");
    wait("the kernel's line in the log", || {
        holds(&logs, name.as_bytes()).then_some(())
    })?;
    let took = begun.elapsed();
    if took > LATEST {
        return Err(format!("a line of the kernel took {took:?} into the log"));
    }
    println!(
        "DIENSTE: a line of the kernel is in the log after {} ms, nobody asked",
        took.as_millis()
    );
    Ok(())
}
