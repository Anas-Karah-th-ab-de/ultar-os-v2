//! OFFEN-PLAN 2.14: the background service of an app that was updated while it ran is ended
//! and started again with the installed version; without that it kept the version before.

mod common;

use common::{wait_state, World};
use ultar_bus::messages::launcher::{InstanceState as S, Role};
use ultar_launcher::appid::AppId;

#[test]
fn a_service_that_runs_the_version_before_is_renewed() {
    let mut world = World::new("service-renew");
    let launcher = world.open_default();
    let service = format!(
        "[permissions]\nbackground = true\n\n[service]\nexec = \"{}\"\nargs = [\"run\"]\nrestart = \"never\"\n",
        common::TESTAPP
    );
    let id = AppId::new("svc").unwrap();
    // nothing runs: nothing to renew
    launcher
        .install(&world.package("svc", "1.0.0", &service, true))
        .unwrap();
    assert!(!launcher.renew_service(&id));
    launcher.start("svc", Role::Service, None).unwrap();
    let first = wait_state(&launcher, "svc", Role::Service, &[S::Running]);
    launcher
        .install(&world.package("svc", "1.1.0", &service, true))
        .unwrap();
    // counter-check: the update alone leaves the run of the version before as it is
    let still = wait_state(&launcher, "svc", Role::Service, &[S::Running]);
    assert_eq!(still.pid, first.pid);
    assert!(launcher.renew_service(&id));
    // started again although its rule is "never": it was renewed, not stopped
    let renewed = common::wait_until_ok(|| {
        launcher
            .list()
            .iter()
            .find(|a| a.app == "svc")
            .and_then(|a| a.instances.iter().find(|i| i.role == Role::Service))
            .is_some_and(|i| i.state == S::Running && i.pid != first.pid && i.pid != 0)
    });
    assert!(renewed, "{:?}", launcher.list());
    // a stop asked for afterwards stays a stop
    launcher.stop("svc", Role::Service).unwrap();
    wait_state(&launcher, "svc", Role::Service, &[S::Stopped]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let after = wait_state(&launcher, "svc", Role::Service, &[S::Stopped]);
    assert_eq!(after.state, S::Stopped);
}
