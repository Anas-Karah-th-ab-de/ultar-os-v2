//! The checks of a service file (part of [`super`]): lists, rights, profiles, deadlines.

use super::{
    valid_name, ConfineFile, ProfileStart, ServiceFile, SpecError, COMPUTE_SERVICES,
    DEVICE_CONSENT_SERVICES, DEVICE_NODE_SERVICES, MAX_DESCRIPTION, MAX_LIST, MAX_PROFILES,
    MAX_TIMEOUT_MS, SYSTEM_PROFILE,
};
use std::collections::BTreeMap;

pub(super) fn timeout(value: Option<u64>, what: &'static str) -> Result<Option<u64>, SpecError> {
    match value {
        Some(ms) if ms == 0 || ms > MAX_TIMEOUT_MS => Err(SpecError::Bound(what)),
        other => Ok(other),
    }
}

/// `switch` names the one bus identity that may switch the service: a system service,
/// never an app. Only a service that is started on request, runs as a user of its own
/// and holds no kernel right (but `compute`) can be given away like that – so the call can never start,
/// stop or bring back anything that matters to the safety of the system.
pub(super) fn check_switch(file: &ServiceFile) -> Result<(), SpecError> {
    let Some(owner) = &file.life.switch else {
        return Ok(());
    };
    let name = owner.strip_prefix("system.").unwrap_or("");
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let named = !name.is_empty() && name.len() <= 48 && name.chars().all(plain);
    let confine = &file.confine;
    // `compute` opens the GPU's and the NPU's compute nodes and nothing else: switching such a service decides
    // where a model is computed, not what the system is protected by
    let rightless = confine.rights.iter().all(|r| r == "compute");
    let harmless = file.life.manual && rightless && confine.user.is_some();
    if named && harmless {
        Ok(())
    } else {
        Err(SpecError::Bound("switch"))
    }
}

pub(super) fn check_lists(file: &ServiceFile) -> Result<(), SpecError> {
    let (life, confine) = (&file.life, &file.confine);
    let dirs = confine.dirs.len() + confine.public_dirs.len() + confine.owners_kept.len();
    if life.after.len() > MAX_LIST || dirs > MAX_LIST || file.program.env.len() > MAX_LIST {
        return Err(SpecError::Bound("list"));
    }
    if confine.groups.len() > ultar_sys::MAX_GROUPS {
        return Err(SpecError::Bound("groups"));
    }
    let relative = confine
        .dirs
        .iter()
        .chain(&confine.public_dirs)
        .any(|dir| !dir.starts_with('/'));
    // (a folder that is not below one of its own is not touched anyway: a slip of the pen)
    let astray = confine.owners_kept.iter().any(|kept| {
        let below = |dir: &String| kept.strip_prefix(dir.as_str());
        let mut own = confine.dirs.iter().chain(&confine.public_dirs);
        !own.any(|dir| below(dir).is_some_and(|rest| rest.starts_with('/')))
    });
    if !file.program.exec.starts_with('/') || relative || astray {
        return Err(SpecError::Path);
    }
    if life.after.iter().any(|name| !valid_name(name)) {
        return Err(SpecError::Name);
    }
    Ok(())
}

/// The rights only named services may keep, and `root_on_linux` only with a user of its own.
pub(super) fn check_rights(confine: &ConfineFile, name: &str) -> Result<(), SpecError> {
    let internal: [(&str, &[&str]); 3] = [
        ("compute", &COMPUTE_SERVICES),
        ("device_nodes", &DEVICE_NODE_SERVICES),
        ("device_consent", &DEVICE_CONSENT_SERVICES),
    ];
    for (right, holders) in internal {
        if confine.rights.iter().any(|r| r == right) && !holders.contains(&name) {
            return Err(SpecError::Right(right.to_owned()));
        }
    }
    crate::spec_devices::check(&confine.rights, &confine.geraete, name)?;
    if confine.root_on_linux && confine.user.is_none() {
        return Err(SpecError::Bound("root_on_linux without user"));
    }
    Ok(())
}

/// The boot profiles of a service; without a table: [`SYSTEM_PROFILE`], started unless `manual`.
pub(super) fn profile_table(
    profiles: Option<BTreeMap<String, ProfileStart>>,
    manual: bool,
) -> Result<BTreeMap<String, ProfileStart>, SpecError> {
    Ok(match profiles {
        // a profile table says everything about starting: `manual` beside it is a contradiction
        Some(_) if manual => return Err(SpecError::Bound("manual beside profiles")),
        Some(table) if table.is_empty() || table.len() > MAX_PROFILES => {
            return Err(SpecError::Bound("profiles"))
        }
        Some(table) if table.keys().any(|name| !valid_name(name)) => return Err(SpecError::Name),
        Some(table) => table,
        None => {
            let start = if manual {
                ProfileStart::Manual
            } else {
                ProfileStart::Start
            };
            BTreeMap::from([(SYSTEM_PROFILE.to_owned(), start)])
        }
    })
}

/// A description for the log: not empty, not too long, no control characters.
pub(super) fn description(text: Option<String>) -> Result<Option<String>, SpecError> {
    match text {
        Some(d) if d.is_empty() || d.len() > MAX_DESCRIPTION || d.chars().any(char::is_control) => {
            Err(SpecError::Bound("description"))
        }
        d => Ok(d),
    }
}
