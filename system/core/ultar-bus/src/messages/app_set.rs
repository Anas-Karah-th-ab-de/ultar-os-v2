//! A set of app ids as a report carries it (`shell.windows`, `audio.streams`): the
//! launcher's ids, sorted, each once, bounded. A report is always the **whole** set, so a
//! lost one is healed by the next; whoever takes one checks it with [`is_app_set`] and
//! treats anything else as "nothing known".

/// Most apps one report names. Neither sender reaches it: the compositor tells the shell at
/// most 64 windows, the sound server opens at most 16 streams.
pub const MAX_APPS: usize = 64;
/// Longest app id in bytes a report names (the launcher's own ids are shorter); a longer
/// text is no app id and is left out.
pub const MAX_APP_ID: usize = 64;

/// The set of `ids` as a report carries it: empty and over-long texts left out, sorted,
/// each once, at most [`MAX_APPS`].
pub fn app_set<I, S>(ids: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let fits = |id: &S| !id.as_ref().is_empty() && id.as_ref().len() <= MAX_APP_ID;
    let mut apps: Vec<String> = ids
        .into_iter()
        .filter(fits)
        .map(|id| id.as_ref().to_owned())
        .collect();
    apps.sort_unstable();
    apps.dedup();
    apps.truncate(MAX_APPS);
    apps
}

/// Whether `apps` is what [`app_set`] makes: bounded, strictly ascending, no empty or
/// over-long id.
pub fn is_app_set(apps: &[String]) -> bool {
    apps.len() <= MAX_APPS
        && apps
            .iter()
            .all(|id| !id.is_empty() && id.len() <= MAX_APP_ID)
        && apps.windows(2).all(|pair| pair[0] < pair[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_is_sorted_without_doubles_and_bounded() {
        let long = "x".repeat(MAX_APP_ID + 1);
        let set = app_set(["files", "acme.notes", "files", "", long.as_str()]);
        assert_eq!(set, ["acme.notes", "files"]);
        assert!(is_app_set(&set));
        assert!(is_app_set(&[]));
        let many = app_set((0..200).map(|n| format!("app{n:03}")));
        assert_eq!(many.len(), MAX_APPS);
        assert!(is_app_set(&many));
    }

    #[test]
    fn what_no_sender_makes_is_no_set() {
        let s = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        assert!(!is_app_set(&s(&["b", "a"])), "not sorted");
        assert!(!is_app_set(&s(&["a", "a"])), "twice");
        assert!(!is_app_set(&s(&[""])), "empty id");
        assert!(!is_app_set(&["x".repeat(MAX_APP_ID + 1)]), "too long");
        let many: Vec<String> = (0..=MAX_APPS).map(|n| format!("app{n:03}")).collect();
        assert!(!is_app_set(&many), "too many");
    }
}
