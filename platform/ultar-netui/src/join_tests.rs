use super::*;
use crate::wifi::tests::net;

#[test]
fn the_password_step_starts_once_and_never_without_a_password() {
    let mut wifi = Wifi::default();
    assert_eq!(wifi.begin_join(true), None, "no step open");
    wifi.ask_password("home", WifiSecurity::Wpa2Personal);
    let j = wifi.joining.clone().unwrap();
    assert!(j.remember && !j.busy && j.failed.is_none());
    assert_eq!(wifi.begin_join(false), None, "nothing typed: nothing sent");
    wifi.set_remember(false);
    assert_eq!(wifi.begin_join(true), Some(("home".into(), false)));
    assert_eq!(wifi.begin_join(true), None, "one try at a time");
    wifi.cancel_join();
    assert_eq!(wifi.joining, None);
}

#[test]
fn the_answer_connects_shows_the_reason_or_asks() {
    let mut wifi = Wifi::default();
    wifi.set_networks(vec![net("home", 70, WifiSecurity::Wpa2Wpa3Personal)]);
    wifi.ask_password("home", WifiSecurity::Wpa2Personal);
    wifi.begin_join(true);
    // a wrong password: the step stays with the reason, its way out is typing again
    assert_eq!(
        wifi.joined("home", Some(JoinOutcome::WrongPassword)),
        Joined::Failed
    );
    let j = wifi.joining.clone().unwrap();
    assert!(!j.busy && j.type_again());
    assert_eq!(j.failed, Some(JoinOutcome::WrongPassword));
    // no answer at all counts as failed, and is not about the password
    wifi.begin_join(true);
    assert_eq!(wifi.joined("home", None), Joined::Failed);
    assert!(!wifi.joining.as_ref().unwrap().type_again());
    assert_eq!(
        wifi.joined("home", Some(JoinOutcome::Connected)),
        Joined::Connected
    );
    assert_eq!(wifi.joining, None);
    // a saved network whose password changed: the step opens with its security
    assert_eq!(
        wifi.joined("home", Some(JoinOutcome::WrongPassword)),
        Joined::AskPassword
    );
    let j = wifi.joining.clone().unwrap();
    assert_eq!(j.security, WifiSecurity::Wpa2Wpa3Personal);
    assert_eq!(j.failed, Some(JoinOutcome::WrongPassword));
    wifi.cancel_join();
    assert_eq!(
        wifi.joined("cafe", Some(JoinOutcome::Timeout)),
        Joined::Unexpected
    );
    assert!(retry_password(JoinOutcome::BadPassword));
    assert!(!retry_password(JoinOutcome::NotFound));
}

#[test]
fn a_typed_name_is_a_network_name_or_nothing() {
    assert_eq!(typed_ssid("  Lab 2 "), Some("Lab 2".into()));
    assert_eq!(typed_ssid("   "), None);
    assert_eq!(typed_ssid(&"x".repeat(33)), None);
    assert_eq!(typed_ssid(&"x".repeat(32)).map(|s| s.len()), Some(32));
}

#[test]
fn a_hidden_network_needs_a_name_and_for_a_secured_one_a_password() {
    let mut wifi = Wifi::default();
    assert_eq!(wifi.begin_hidden("attic", true), Ok(None), "no step open");
    wifi.ask_hidden();
    let j = wifi.joining.clone().unwrap();
    assert!(j.hidden && j.remember && j.ssid.is_empty());
    assert_eq!(
        j.security,
        WifiSecurity::Wpa2Personal,
        "the usual one first"
    );
    assert_eq!(wifi.begin_hidden("  ", true), Err(HiddenProblem::Name));
    assert_eq!(
        wifi.begin_hidden("attic", false),
        Err(HiddenProblem::Password)
    );
    wifi.set_hidden_security(WifiSecurity::Open);
    let open = Some(("attic".to_string(), WifiSecurity::Open, true));
    assert_eq!(wifi.begin_hidden(" attic ", false), Ok(open));
    assert_eq!(
        wifi.begin_hidden("attic", false),
        Ok(None),
        "one try at a time"
    );
    // the answer goes to the step of the typed name
    assert_eq!(
        wifi.joined("attic", Some(JoinOutcome::NotFound)),
        Joined::Failed
    );
    let j = wifi.joining.clone().unwrap();
    assert!(j.hidden && !j.busy);
    assert_eq!(j.failed, Some(JoinOutcome::NotFound));
    assert_eq!(HIDDEN_SECURITY.len(), 3);
}

#[test]
fn one_join_runs_at_a_time_and_its_answer_ends_it() {
    let mut wifi = Wifi::default();
    assert!(wifi.begin_direct("cafe"));
    assert_eq!(wifi.join_running(), Some("cafe"));
    assert!(!wifi.begin_direct("home"), "one at a time");
    assert_eq!(
        wifi.joined("cafe", Some(JoinOutcome::Connected)),
        Joined::Connected
    );
    assert_eq!(wifi.join_running(), None);
    wifi.ask_password("home", WifiSecurity::Wpa2Personal);
    wifi.begin_join(true);
    assert_eq!(wifi.join_running(), Some("home"));
    assert!(!wifi.begin_direct("cafe"));
}
