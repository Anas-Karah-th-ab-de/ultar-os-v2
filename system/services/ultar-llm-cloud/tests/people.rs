//! One person at a time (`docs/archiv/architecture/adr-personen.md`): the real `ultar-llm-cloud` keeps
//! key, choice and count of each person apart.

mod common;

use common::*;
use std::time::Duration;
use ultar_bus::messages::llm_cloud::{ClearKey, CloudState, Saved};
use ultar_svckit::testkit::{wait_until, WAIT};

/// OFFEN-PLAN 1.6: a key is paid by the person who entered it, and sends words to the provider
/// they chose: for the next person in front there is none, and nobody has one at the sign-in
/// screen. The first person in front keeps what the device had.
#[test]
fn a_key_thinks_only_for_the_person_who_entered_it() {
    let b = bench("llmcloud-people");
    let done = Saved::default_ok();
    assert_eq!(call(&b.settings, &set("sk-good")).unwrap(), done);
    let big = choose("claude", "", "claude-opus-5-5");
    assert_eq!(call(&b.settings, &big).unwrap(), done);
    b.world.person_in_front(Some("amal"));
    std::thread::sleep(Duration::from_millis(300));
    let hers = |s: &CloudState| s.verified && s.model == "claude-opus-5-5";
    state(&b.helper, hers);
    assert!(call(&b.helper, &ask()).unwrap().ok);
    for other in [None, Some("omar")] {
        b.world.person_in_front(other);
        let now = state(&b.helper, |s| !s.configured);
        assert!(now.models.is_empty() && now.model != "claude-opus-5-5");
        assert_eq!(now.usage.month_requests, 0, "her count is hers");
        let before = b.claude.lock().unwrap().len();
        assert!(!call(&b.helper, &ask()).unwrap().ok, "{other:?}");
        assert_eq!(b.claude.lock().unwrap().len(), before, "nothing was sent");
    }
    // a key of his own does not replace hers
    assert_eq!(call(&b.settings, &set("sk-good")).unwrap(), done);
    state(&b.helper, |s| s.verified && s.model != "claude-opus-5-5");
    assert_eq!(call(&b.settings, &ClearKey {}).unwrap(), done);
    b.world.person_in_front(Some("amal"));
    state(&b.helper, |s| hers(s) && s.usage.month_requests == 1);
    assert!(call(&b.helper, &ask()).unwrap().ok);
}

/// Her account is removed: her key goes with it, also when the service hears of it only at its
/// next start; what the others entered stays.
#[test]
fn the_key_of_a_removed_account_is_deleted() {
    let b = bench("llmcloud-removed");
    let folder = |name: &str| b.world.dir.join("state/people").join(name);
    for name in ["amal", "omar"] {
        b.world.person_in_front(Some(name));
        state(&b.helper, |s| !s.configured);
        assert_eq!(
            call(&b.settings, &set("sk-good")).unwrap(),
            Saved::default_ok()
        );
        assert!(folder(name).join("key").exists());
    }
    b.world.accounts_removed(&["amal", "../people/omar"]);
    assert!(wait_until(WAIT, || !folder("amal").exists()));
    assert!(folder("omar").join("key").exists());
}
