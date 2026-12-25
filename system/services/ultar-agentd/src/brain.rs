//! Where the helper thinks. A device that cannot run a model gets the smallest help – unless
//! a paired device lends its model; and a device with a small model prefers a paired
//! device with a better one.

use ultar_bus::messages::agent::Brain;
use ultar_bus::messages::llm::LlmState;
use ultar_bus::messages::llm_cloud::CloudState;
use ultar_bus::messages::mesh_model::Lender;

/// The brain for now and, for a lent model, the lending device's name.
/// `lenders`: paired devices that lend a model, best first.
pub fn choose(local: &LlmState, lenders: &[Lender]) -> (Brain, String) {
    let best = lenders.first();
    match best {
        Some(lender) if !local.ready || lender.class > local.class => {
            (Brain::Mesh(lender.device.clone()), lender.name.clone())
        }
        _ if local.ready => (Brain::Local, String::new()),
        _ => (Brain::Minimal, String::new()),
    }
}

/// The name shown while the helper thinks with the bought helper key (a brand, the same in
/// every language).
pub const HELPER_KEY_NAME: &str = "Ultar";

/// As [`choose`], with the last way: when neither this device nor a paired one has a
/// model, a large model in the internet – with the bought helper key (`helper_key`: the
/// account's function `helper` runs; already paid, so before the person's own key) or with
/// the key the person entered. Never preferred over a model on the person's own devices,
/// however small that one is.
pub fn choose_with_cloud(
    local: &LlmState,
    lenders: &[Lender],
    cloud: &CloudState,
    helper_key: bool,
) -> (Brain, String) {
    match choose(local, lenders) {
        (Brain::Minimal, _) if helper_key => (Brain::Cloud, HELPER_KEY_NAME.to_owned()),
        (Brain::Minimal, _) if cloud.configured => (Brain::Cloud, cloud.provider_name().to_owned()),
        own => own,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::llm::ModelClass;
    use ultar_bus::messages::llm_cloud::ProviderInfo;

    fn local(ready: bool, class: ModelClass) -> LlmState {
        LlmState {
            ready,
            model: "m".into(),
            class,
            loading: false,
        }
    }

    fn lender(class: ModelClass) -> Lender {
        Lender {
            device: "desk".into(),
            name: "Desk".into(),
            class,
        }
    }

    #[test]
    fn a_device_without_any_model_gets_the_smallest_help() {
        let none = local(false, ModelClass::Small);
        assert_eq!(choose(&none, &[]), (Brain::Minimal, String::new()));
    }

    #[test]
    fn a_weak_device_thinks_with_a_paired_device_that_lends_its_model() {
        let none = local(false, ModelClass::Small);
        let lent = choose(&none, &[lender(ModelClass::Small)]);
        assert_eq!(lent, (Brain::Mesh("desk".into()), "Desk".into()));
        // A small own model, a better one in the mesh: the better one.
        let small = local(true, ModelClass::Small);
        assert_eq!(
            choose(&small, &[lender(ModelClass::Large)]).0,
            Brain::Mesh("desk".into())
        );
    }

    #[test]
    fn an_own_model_that_is_as_good_stays_at_home() {
        let medium = local(true, ModelClass::Medium);
        assert_eq!(
            choose(&medium, &[lender(ModelClass::Medium)]).0,
            Brain::Local
        );
        assert_eq!(
            choose(&medium, &[lender(ModelClass::Small)]).0,
            Brain::Local
        );
        assert_eq!(choose(&medium, &[]).0, Brain::Local);
    }

    #[test]
    fn the_cloud_is_the_last_way_and_needs_the_persons_key() {
        let cloud = |configured| CloudState {
            configured,
            provider: "claude".into(),
            providers: vec![ProviderInfo {
                id: "claude".into(),
                name: "Claude".into(),
                needs_endpoint: false,
            }],
            ..CloudState::default()
        };
        let none = local(false, ModelClass::Small);
        let small = local(true, ModelClass::Small);
        // no key: the smallest help, as before
        assert_eq!(
            choose_with_cloud(&none, &[], &cloud(false), false).0,
            Brain::Minimal
        );
        assert_eq!(
            choose_with_cloud(&none, &[], &cloud(true), false),
            (Brain::Cloud, "Claude".into())
        );
        // any model on the person's own devices comes first, even a small one
        assert_eq!(
            choose_with_cloud(&small, &[], &cloud(true), false).0,
            Brain::Local
        );
        let lent = choose_with_cloud(&none, &[lender(ModelClass::Small)], &cloud(true), false);
        assert_eq!(lent.0, Brain::Mesh("desk".into()));
    }

    #[test]
    fn the_bought_helper_key_is_the_last_way_before_the_persons_own_key() {
        let none = local(false, ModelClass::Small);
        let own_key = CloudState {
            configured: true,
            ..CloudState::default()
        };
        // bought, no key of one's own: the large model through the account
        assert_eq!(
            choose_with_cloud(&none, &[], &CloudState::default(), true),
            (Brain::Cloud, HELPER_KEY_NAME.into())
        );
        // bought and an own key: the bought one (already paid)
        assert_eq!(
            choose_with_cloud(&none, &[], &own_key, true).1,
            HELPER_KEY_NAME
        );
        // never before the person's own devices
        let small = local(true, ModelClass::Small);
        assert_eq!(
            choose_with_cloud(&small, &[], &own_key, true).0,
            Brain::Local
        );
        let lent = choose_with_cloud(&none, &[lender(ModelClass::Small)], &own_key, true);
        assert_eq!(lent.0, Brain::Mesh("desk".into()));
    }
}
