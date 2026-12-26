//! How much the person's own key of the cloud model was used, and the most it may be
//! (OFFEN-PLAN 5.8): on the wide window and on the phone.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::llm_cloud::{CloudState, Limits, ProviderInfo, Usage};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;

fn cloud(configured: bool) -> CloudState {
    CloudState {
        configured,
        verified: configured,
        provider: "claude".into(),
        providers: vec![ProviderInfo {
            id: "claude".into(),
            name: "Claude".into(),
            needs_endpoint: false,
        }],
        usage: Usage {
            day_requests: 1_234,
            month_requests: 2_000,
            month_input_tokens: 1_500_000,
            month_output_tokens: 250_000,
            month_helper_requests: 0,
        },
        limits: Limits {
            day_requests: 5_000,
            month_tokens: 5_000_000,
        },
        ..CloudState::default()
    }
}

fn world(cloud: CloudState) -> Shared {
    let world = groups_world::world();
    world.borrow_mut().system.cloud = Some(cloud);
    world
}

#[test]
fn the_use_is_shown_with_its_limit_in_every_language() {
    for (lang, day, month) in [
        (Lang::De, "1.234 von höchstens 5.000", "1.750.000"),
        (Lang::En, "1,234 of at most 5,000", "1,750,000"),
        (Lang::Ar, "1٬234 من 5٬000 كحدّ أقصى", "1٬750٬000"),
    ] {
        let mut app = tall(&world(cloud(true)), lang, "assistant", 2200.0);
        let said = said(&mut app);
        let plain = |t: &str| t.replace(['٬', ',', '.'], "");
        assert!(plain(&said).contains(&plain(day)), "{lang:?}\n{said}");
        assert!(plain(&said).contains(&plain(month)), "{lang:?}\n{said}");
        shot(&mut app, &format!("ober-cloud-grenzen-{}", lang.code()));
    }
}

/// Draft board *AssistantCloudLimits*: the limits have a card of their own below the one of the key,
/// and what is reached stands right above it.
#[test]
fn the_limits_have_a_card_of_their_own() {
    let mut full = cloud(true);
    full.usage.day_requests = 5_000;
    // the card around the row of a control
    let card = |app: &mut App, act: Act| {
        let row = app.ui.parent(node(app, act)).expect("its row");
        let card = app.ui.parent(row).expect("its card");
        app.ui.layout();
        app.ui.rect(card).expect("on the page")
    };
    for lang in LANGS {
        let mut app = tall(&world(full.clone()), lang, "assistant", 2200.0);
        let words = word(&app, "app.settings.cloud.limit.reached");
        let reached = places(&mut app, &words)[0];
        let key = card(&mut app, Act::CloudKey);
        let limits = card(&mut app, Act::CloudRequests);
        let order = [key, reached, limits];
        assert!(
            order.windows(2).all(|w| w[0].bottom() < w[1].y),
            "{lang:?}: {order:?}"
        );
    }
    // nothing to count: no card
    let mut app = tall(&world(cloud(false)), Lang::En, "assistant", 2200.0);
    assert!(!said(&mut app).contains("Cloud model: use and limits"));
}

#[test]
fn a_limit_is_chosen_and_said_when_it_is_reached() {
    let world = world(cloud(true));
    let mut app = tall(&world, Lang::En, "assistant", 2200.0);
    assert!(!said(&mut app).contains("Your limit is reached"));
    // 100, 500, 1 000, 5 000, none
    choose(&mut app, Act::CloudRequests, 1);
    assert_eq!(last(&world), "llmcloud.set_limits 500 5000000");
    let text = said(&mut app);
    assert!(text.contains("Your limit is reached"), "{text}");
    assert!(text.contains("again tomorrow"), "{text}");
    choose(&mut app, Act::CloudTokens, 0);
    assert_eq!(last(&world), "llmcloud.set_limits 500 1000000");
    assert!(said(&mut app).contains("again next month"));
    // no limit at all
    choose(&mut app, Act::CloudRequests, 4);
    choose(&mut app, Act::CloudTokens, 4);
    assert_eq!(last(&world), "llmcloud.set_limits 0 0");
    let text = said(&mut app);
    assert!(text.contains("no limit") && !text.contains("Your limit is reached"));
    // the choice in use again asks nobody
    let calls = log(&world).len();
    choose(&mut app, Act::CloudTokens, 4);
    assert_eq!(log(&world).len(), calls);
}

#[test]
fn without_a_key_only_the_bought_key_counts_and_a_phone_shows_the_rows() {
    let mut bought = cloud(false);
    bought.usage.month_helper_requests = 77;
    let mut app = tall(&world(bought), Lang::En, "assistant", 2200.0);
    assert!(app.view.node(Act::CloudRequests).is_none());
    let text = said(&mut app);
    assert!(text.contains("bought helper key") && text.contains("77"));

    let mut app = phone(&world(cloud(true)), Lang::Ar, "assistant", 3600.0);
    assert!(app.view.node(Act::CloudRequests).is_some());
    assert!(app.view.node(Act::CloudTokens).is_some());
    assert_eq!(untranslated(&mut app), Vec::<String>::new());
    shot(&mut app, "ober-cloud-grenzen-handy");
}
