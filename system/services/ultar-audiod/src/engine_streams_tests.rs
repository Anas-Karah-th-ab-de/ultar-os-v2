//! Flow test of `audio.streams` in the engine: which apps hold a stream, told on change.

use super::*;

fn told(r: &mut Rig) -> Vec<Vec<Holder>> {
    let all = std::mem::take(&mut r.events);
    let streams = |e: Event| match e {
        Event::Streams(holders) => Some(holders),
        _ => None,
    };
    all.into_iter().filter_map(streams).collect()
}

#[test]
fn the_apps_with_an_open_stream_are_told_when_the_set_changes() {
    let who = [
        ("app.browser", play_rights()),
        ("app.foreign", play_rights()),
        ("system.calld", call_rights()),
    ];
    let mut r = Rig::new("streams", &who);
    // the browser's own socket, and the socket all apps from other systems share
    let me = my_uid();
    r.eng.listeners[0].app = Some("browser".into());
    let members = Members::default();
    members.lock().unwrap().push(me);
    r.eng.listeners[1].profile = Some(("app.foreign".into(), members));
    let (browser, foreign) = (Holder::App("browser".into()), Holder::Uid(me));
    r.run(20);
    assert!(told(&mut r).is_empty(), "nobody yet: nothing to tell");
    // opened: the app of the socket, and on the shared socket the user behind the connection
    let a = r.connect("app.browser", media()).unwrap();
    r.run(20);
    assert_eq!(told(&mut r), [vec![browser.clone()]]);
    let b = r.connect("app.foreign", media()).unwrap();
    r.run(20);
    assert_eq!(told(&mut r), [vec![browser.clone(), foreign.clone()]]);
    // a second stream of the same app and a system service's call: the set is the same
    let b2 = r.connect("app.foreign", media()).unwrap();
    let call = r.connect("system.calld", capture(48_000, 1)).unwrap();
    r.run(200);
    assert!(told(&mut r).is_empty(), "told without a change");
    // one of two streams closed: the app still holds one
    drop(b2);
    r.run(200);
    assert!(told(&mut r).is_empty());
    // closed
    drop(b);
    r.run(200);
    assert_eq!(told(&mut r), [vec![browser]]);
    drop(a);
    r.run(200);
    assert_eq!(told(&mut r), [Vec::<Holder>::new()]);
    drop(call);
}

#[test]
fn an_app_turned_down_plays_softer_and_streams_it_opens_later_too() {
    let mut r = Rig::build(
        "appvol",
        &[("app.browser", play_rights())],
        known_uid(my_uid()),
        Some("browser"),
    );
    r.plug();
    let browser = [Holder::App("browser".into())];
    let mut a = r.connect("app.browser", media()).unwrap();
    let play = |r: &mut Rig, s: &mut Stream| {
        for _ in 0..100 {
            s.push(&level(240, 0.4)).unwrap();
            r.step();
        }
    };
    play(&mut r, &mut a);
    assert!((tail_level(&r.played(), 400) - 0.4).abs() < 0.003);
    r.eng.set_app_volume(&browser, 500);
    play(&mut r, &mut a);
    let half = tail_level(&r.played(), 400);
    assert!((half - 0.2).abs() < 0.003, "{half}");
    // a new stream of the same app starts at the app's volume
    drop(a);
    r.run(200);
    let mut b = r.connect("app.browser", media()).unwrap();
    play(&mut r, &mut b);
    assert!((tail_level(&r.played(), 400) - 0.2).abs() < 0.003);
    // back to full
    r.eng.set_app_volume(&browser, 1000);
    play(&mut r, &mut b);
    assert!((tail_level(&r.played(), 400) - 0.4).abs() < 0.003);
}

#[test]
fn the_level_is_told_every_100_ms_only_while_watched_and_names_the_watcher() {
    let mut r = Rig::new("level", &[("app.browser", play_rights())]);
    r.eng.set_level_watch(vec!["app.settings".into()]);
    for _ in 0..200 {
        r.mic(&level(240, 0.5));
        r.step();
    }
    let levels: Vec<u8> = (r.events.iter())
        .filter_map(|e| match e {
            Event::Level(p) => Some(*p),
            _ => None,
        })
        .collect();
    assert!(
        (levels.len() as i64 - 10).abs() <= 1,
        "{} levels in 1 s",
        levels.len()
    );
    assert!(
        levels.iter().skip(1).all(|p| (90..=96).contains(p)),
        "{levels:?}"
    );
    let users = (r.events.iter()).find_map(|e| match e {
        Event::Mic(u) => Some(u.clone()),
        _ => None,
    });
    assert_eq!(
        users,
        Some(vec!["app.settings".to_string()]),
        "the mark says who listens"
    );
    r.events.clear();
    r.eng.set_level_watch(Vec::new());
    for _ in 0..100 {
        r.mic(&level(240, 0.5));
        r.step();
    }
    assert!(
        !r.events.iter().any(|e| matches!(e, Event::Level(_))),
        "nobody watches"
    );
}

/// Behind the last sound the card's ring is filled with silence (HDA and AC'97 walk round in
/// 16 384 frames); without it the last piece sounded again and again. Then nothing more is
/// written, and the loop may sleep.
#[test]
fn the_cards_ring_is_silent_after_the_last_sound() {
    let mut r = Rig::new("tail", &[("system.web", play_rights())]);
    let mut a = r.connect("system.web", media()).unwrap();
    for _ in 0..40 {
        a.push(&level(240, 0.4)).unwrap();
        r.step();
    }
    drop(a);
    r.run(1_000);
    let played = r.played();
    let last = played.iter().rposition(|s| *s != 0).unwrap() / 2;
    let behind = played.len() / 2 - last;
    assert!((16_384..24_000).contains(&behind), "{behind} silent frames");
    assert!(r.eng.idle());
    r.run(500);
    assert_eq!(r.played().len(), played.len(), "nothing more is written");
}
