//! The processes this process can see, read from `/proc` (no system call of its own).

/// The processes that do not run as user `uid`: id and name, in the order the kernel lists them.
/// A process whose state cannot be read counts as somebody else's; its name is empty when that
/// cannot be read either.
pub fn not_of(uid: u32) -> Vec<(u32, String)> {
    let own = format!("Uid:\t{uid}\t");
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status"));
            !status.is_ok_and(|s| s.contains(&own))
        })
        .map(|pid| {
            let name = std::fs::read_to_string(format!("/proc/{pid}/comm"));
            (pid, name.unwrap_or_default().trim().to_owned())
        })
        .collect()
}

/// The user the process `pid` runs as (`None`: there is no such process, or it cannot be seen).
pub fn user_of(pid: u32) -> Option<u32> {
    let meta = std::fs::metadata(format!("/proc/{pid}")).ok()?;
    Some(std::os::unix::fs::MetadataExt::uid(&meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_its_own_users_and_somebody_elses_for_others() {
        let me = std::process::id();
        let listed = |uid: u32| not_of(uid).iter().any(|(pid, _)| *pid == me);
        assert!(!listed(crate::uid()));
        assert!(listed(crate::uid().wrapping_add(1)));
        let all = not_of(crate::uid().wrapping_add(1));
        assert!(all.iter().any(|(pid, name)| *pid == me && !name.is_empty()));
        assert_eq!(user_of(me), Some(crate::uid()));
        assert_eq!(user_of(u32::MAX), None);
    }
}
