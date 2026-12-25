//! On the Ultar kernel: `/proc/ultar/rechte` against the shipped definitions (SECURITY-AUDIT S-09,
//! plan 5.6). Root only for the test and the service manager it starts; every running service with
//! the user, the kernel rights, the system call filter (`-` = none) and the network lock its file names.

use crate::setup::{ASLEEP, SERVICES};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use ultar_bus::Client;
use ultar_init::spec::ServiceSpec;

/// Programs that may run as root in this run: the test itself and the service manager (also its
/// launcher, until that becomes the service under the service's own user).
const ROOT_ALLOWED: [&str; 2] = ["dienstetest", "ultar-init"];

/// One line of the table (`pid uid gid rechte gruppe filter netz name`).
struct Row<'a> {
    pid: u32,
    uid: u32,
    rights: u64,
    filter: &'a str,
    netz: &'a str,
    name: &'a str,
}

fn rows(table: &str) -> Vec<Row<'_>> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() != 8 {
                return None;
            }
            Some(Row {
                pid: f[0].parse().ok()?,
                uid: f[1].parse().ok()?,
                rights: u64::from_str_radix(f[3], 16).ok()?,
                filter: f[5],
                netz: f[6],
                name: f[7],
            })
        })
        .collect()
}

/// One look at the table; `services`: the running services init reports (name, uid, pid).
fn check_once(table: &str, services: &[(String, u32, u32)]) -> Result<(), String> {
    let rows = rows(table);
    if let Some(row) = rows
        .iter()
        .find(|r| r.uid == 0 && !ROOT_ALLOWED.contains(&r.name))
    {
        return Err(format!("root process {} {} not allowed", row.pid, row.name));
    }
    for (name, _, pid) in services {
        let (_, text) = SERVICES
            .iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| format!("{name}: not a service of the run"))?;
        let spec = ServiceSpec::parse(text, name).map_err(|e| format!("{name}: {e:?}"))?;
        let row = rows
            .iter()
            .find(|r| r.pid == *pid)
            .ok_or_else(|| format!("{name}: pid {pid} not in the table"))?;
        let filter = spec
            .confinement
            .syscalls
            .map_or("-".to_owned(), |p| p.filter().anzahl().to_string());
        let file = (spec.confinement.uid.unwrap_or(0), spec.confinement.rights);
        if (row.uid, row.rights, row.filter) != (file.0, file.1, filter.as_str()) {
            return Err(format!(
                "{name}: uid {} rights {:x} filter {}, its file {} {:x} {filter}",
                row.uid, row.rights, row.filter, file.0, file.1
            ));
        }
        let netz = match spec.confinement.netz {
            Some(ultar_init::spec::Netz::Aus) => "aus",
            _ => "an",
        };
        if row.netz != netz {
            return Err(format!("{name}: netz {}, its file {netz}", row.netz));
        }
    }
    Ok(())
}

/// Checks everything that runs now, also a service that a call woke up (one just started may still be
/// its launcher: it is looked at again).
pub fn now(admin: &Client) -> Result<(), String> {
    let source = ultar_hal_system::SystemSource::running();
    let mut last = String::new();
    let seen = crate::wait("everything as its file says", || {
        let table = source.kernel_rights_table();
        // (`None`: not the Ultar kernel)
        let ok = table.map_or(Ok(()), |t| check_once(&t, &crate::running(admin)));
        ok.map_err(|what| last = what).ok()
    });
    seen.map_err(|e| format!("{e}: {last}"))
}

/// Whether something may have woken the resting service `name` already: who is signed in is told as
/// soon as the session service runs (on a busy computer long before the last service is up).
fn may_wake(name: &str, services: &[(String, u32, u32)]) -> bool {
    let hears = |(n, file): &(&str, &str)| *n == name && file.contains("\"topic:session.state\"");
    services.iter().any(|s| s.0 == "sessiond") && SERVICES.iter().any(hears)
}

/// Waits until every service that starts with the system has run as its file says (a service just
/// started may still be its launcher: it is looked at again). Each is checked while it runs: one
/// that nobody needs has gone to rest a while later (`idle_stop`).
pub fn check(admin: &Client) -> Result<(), String> {
    let source = ultar_hal_system::SystemSource::running();
    let names = SERVICES.iter().map(|(name, _)| *name);
    let mut open: BTreeSet<&str> = names.filter(|name| !ASLEEP.contains(name)).collect();
    let deadline = Instant::now() + crate::WAIT;
    let mut last = String::new();
    while !open.is_empty() {
        if Instant::now() > deadline {
            return Err(format!(
                "services not up as their files say: {open:?} {last}"
            ));
        }
        let services = crate::running(admin);
        // services that run only while somebody needs them are not started with the system
        let woken = |name: &str| ASLEEP.contains(&name) && !may_wake(name, &services);
        if let Some((name, _, _)) = services.iter().find(|s| woken(&s.0)) {
            return Err(format!(
                "{name} should sleep and was started with the system"
            ));
        }
        let table = source.kernel_rights_table();
        match table.map_or(Ok(()), |table| check_once(&table, &services)) {
            Ok(()) => open.retain(|name| !services.iter().any(|(s, _, _)| s == name)),
            Err(what) => last = what,
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    if source.kernel_rights_table().is_some() {
        println!(
            "DIENSTE: rechte root only {ROOT_ALLOWED:?}, {} services as their files say",
            SERVICES.len() - ASLEEP.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "     pid    uid    gid rechte gruppe filter netz name\n\
        7 0 0 1ffff 2 - an dienstetest\n\
        8 0 0 1ffff 2 - an ultar-init\n\
        9 802 802 0 2 330 aus ultar-logd\n";

    #[test]
    fn root_beyond_the_list_fails() {
        assert!(check_once(TABLE, &[]).is_ok());
        let more = format!("{TABLE}10 0 0 0 2 - an ultar-netd\n");
        assert!(check_once(&more, &[]).unwrap_err().contains("ultar-netd"));
    }
}
