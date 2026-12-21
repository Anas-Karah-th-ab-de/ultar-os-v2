use super::*;
use ultar_bus::encode;
use ultar_bus::messages::update::Phase;

fn event<T: Topic>(message: &T) -> RawEvent {
    RawEvent {
        topic: T::TOPIC.to_owned(),
        version: T::VERSION,
        retained: T::RETAINED,
        payload: encode(message).unwrap(),
    }
}

#[test]
fn encryption_is_what_the_kernel_says_and_nothing_else() {
    assert_eq!(encryption(Some("open\n")), Some(true));
    assert_eq!(encryption(Some("none")), Some(false));
    assert_eq!(
        encryption(Some("locked")),
        Some(false),
        "not opened at start"
    );
    assert_eq!(encryption(None), None, "another kernel: unknown");
    assert_eq!(encryption(Some("maybe")), None);
}

#[test]
fn the_start_chain_is_checked_only_with_a_signed_verified_root() {
    let verified =
        "/dev/mapper/ultar-root is active.\n  type:        VERITY\n  status:      verified\n";
    let corrupted = "  type:        VERITY\n  status:      corrupted\n";
    assert_eq!(
        boot_chain(false, Some(verified), true),
        None,
        "unprotected start"
    );
    assert_eq!(boot_chain(true, Some(verified), true), Some(true));
    assert_eq!(
        boot_chain(true, Some(verified), false),
        None,
        "a hash nobody signed proves nothing"
    );
    assert_eq!(boot_chain(true, Some(corrupted), true), Some(false));
    assert_eq!(
        boot_chain(true, None, true),
        Some(false),
        "described, not active"
    );
}

#[test]
fn the_reports_of_the_services_fill_the_facts() {
    let mut gather = Gather::at_boot(Some(true), None);
    assert_eq!(gather.facts().firewall, None, "nothing reported yet");
    let closed = FirewallState { up: true, open: 0 };
    assert!(gather.event(&event(&closed)));
    assert_eq!(gather.facts().firewall, Some(true));
    assert!(
        !gather.event(&event(&closed)),
        "unchanged: nothing to publish"
    );
    assert!(gather.event(&event(&FirewallState { up: true, open: 2 })));
    assert_eq!(gather.facts().firewall, Some(false));
    assert_eq!(
        gather.facts().firewall_up,
        Some(true),
        "up, ports open: not down"
    );
    assert!(gather.event(&event(&FirewallState { up: false, open: 0 })));
    assert_eq!(
        (gather.facts().firewall, gather.facts().firewall_up),
        (Some(false), Some(false))
    );
    let idle = Progress {
        phase: Phase::Idle,
        done: 0,
        total: 0,
        version: None,
        critical: false,
        notes_key: None,
        error_key: None,
    };
    assert!(gather.event(&event(&idle)));
    assert_eq!(gather.facts().update, Some(UpdateHint::Current));
    let on = Changed {
        key: UNSIGNED.to_owned(),
        value: SettingValue::Flag(true),
    };
    assert!(gather.event(&event(&on)));
    assert_eq!(gather.facts().unsigned_allowed, Some(true));
    let other = Changed {
        key: "display.scale".to_owned(),
        value: SettingValue::Flag(true),
    };
    assert!(!gather.event(&event(&other)));
    // the developer access's switch (OFFEN-PLAN 7.6)
    let ssh = |on| ultar_bus::messages::ssh::SshState { on, keys: 1 };
    assert_eq!(gather.facts().ssh, None);
    assert!(gather.event(&event(&ssh(true))));
    assert_eq!(gather.facts().ssh, Some(true));
    assert!(gather.event(&event(&ssh(false))));
    assert_eq!(gather.facts().ssh, Some(false));
    assert!(gather.unsigned(None), "not set: the default forbids them");
    assert_eq!(gather.facts().unsigned_allowed, Some(false));
    assert_eq!(
        gather.facts().encrypted,
        Some(true),
        "the start's facts stay"
    );
}

#[test]
fn a_report_that_does_not_decode_proves_nothing() {
    let mut gather = Gather::at_boot(None, None);
    gather.event(&event(&FirewallState { up: true, open: 0 }));
    let mut bad = event(&FirewallState { up: true, open: 0 });
    bad.payload = vec![0xFF; 3];
    assert!(gather.event(&bad));
    assert_eq!(gather.facts().firewall, None);
}
