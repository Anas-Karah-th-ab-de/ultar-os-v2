//! A session of the source over a scripted screen: what is sent, how fast, what is carried
//! out and when.
mod common;
use common::{Fake, Shared};
use std::collections::VecDeque;
use std::time::Duration;
use ultar_bus::messages::mesh_view::{Button, RemoteInput};
use ultar_screend::diff::{Rect, BPP};
use ultar_screend::engine::{Engine, Sink, Step};
use ultar_screend::pace::{IDLE_MAX, MIN};
use ultar_screend::screen::ScreenError;

#[derive(Default)]
struct Mesh {
    taken: Vec<(Rect, Vec<u8>)>,
    refuse: bool,
    /// So many rectangles find room until the other side has answered (`None`: always room).
    room: Option<usize>,
    offered: usize,
    sizes: Vec<(u32, u32)>,
    over: bool,
}

impl Sink for Mesh {
    fn size(&mut self, width: u32, height: u32) -> bool {
        self.sizes.push((width, height));
        !self.over
    }

    fn picture(&mut self, rect: Rect, data: Vec<u8>) -> bool {
        self.offered += 1;
        if self.refuse || self.room == Some(0) {
            return false;
        }
        self.room = self.room.map(|n| n - 1);
        self.taken.push((rect, data));
        true
    }
}

fn rig(w: u32, h: u32) -> (Engine<Fake>, Shared) {
    let screen = Shared::new(w, h, 1);
    let (engine, size) = Engine::begin(Fake(screen.clone())).unwrap();
    assert_eq!(size, (w, h));
    (engine, screen)
}

fn look(e: &mut Engine<Fake>, mesh: &mut Mesh, input: &mut VecDeque<RemoteInput>) -> Step {
    e.step(&mut || input.pop_front(), mesh)
}

#[test]
fn the_first_look_sends_everything_then_only_what_changed() {
    let (mut e, screen) = rig(200, 70);
    let (mut mesh, mut input) = (Mesh::default(), VecDeque::new());
    assert_eq!(look(&mut e, &mut mesh, &mut input), Step::Wait(MIN));
    let sent: u32 = mesh.taken.iter().map(|(r, _)| r.w * r.h).sum();
    assert_eq!(sent, 200 * 70, "the whole screen once");
    // Quiet: nothing is sent and the next look comes later and later, up to the maximum.
    mesh.taken.clear();
    let mut waits = Vec::new();
    for _ in 0..6 {
        if let Step::Wait(d) = look(&mut e, &mut mesh, &mut input) {
            waits.push(d);
        }
    }
    assert!(mesh.taken.is_empty());
    assert_eq!(*waits.last().unwrap(), IDLE_MAX);
    assert!(waits.windows(2).all(|w| w[0] <= w[1]));
    // One pixel changes: one rectangle with exactly that pixel, and full speed again.
    screen.poke(70, 5, 99);
    assert_eq!(look(&mut e, &mut mesh, &mut input), Step::Wait(MIN));
    assert_eq!(mesh.taken.len(), 1);
    let (rect, data) = &mesh.taken[0];
    // the tile that holds the pixel (x 64..128), cut out of the screen
    assert_eq!(
        *rect,
        Rect {
            x: 64,
            y: 0,
            w: 64,
            h: 64
        }
    );
    assert_eq!(data[(5 * 64 + 6) * BPP], 99);
}

#[test]
fn a_slow_link_is_retried_not_buffered_and_the_rate_drops() {
    let (mut e, screen) = rig(128, 64);
    let (mut mesh, mut input) = (
        Mesh {
            refuse: true,
            ..Mesh::default()
        },
        VecDeque::new(),
    );
    let mut last = MIN;
    for _ in 0..4 {
        if let Step::Wait(d) = look(&mut e, &mut mesh, &mut input) {
            assert!(d >= last, "never faster while the link refuses");
            last = d;
        }
    }
    assert!(last > MIN);
    assert_eq!(
        mesh.offered, 4,
        "offered again at every look, one try each, nothing queued"
    );
    // The link recovers: the same screen is delivered completely.
    mesh.refuse = false;
    look(&mut e, &mut mesh, &mut input);
    assert_eq!(
        mesh.taken.iter().map(|(r, _)| r.w * r.h).sum::<u32>(),
        128 * 64
    );
    let _ = screen;
}

/// A whole screen is more than the mesh keeps on its way, also on a fast link: it goes on at full
/// speed as long as something is taken. Before, every look that did not get rid of everything
/// doubled the wait, and the first picture of 1920 × 1080 took ten seconds (two installed
/// devices, 25.12.2026).
#[test]
fn a_whole_screen_follows_at_full_speed_while_the_link_takes_some_of_it() {
    let (mut e, _screen) = rig(1920, 1080);
    let (mut mesh, mut input) = (Mesh::default(), VecDeque::new());
    let (mut looks, mut time) = (0, Duration::ZERO);
    loop {
        mesh.room = Some(ultar_mesh::view::WINDOW as usize);
        let Step::Wait(wait) = look(&mut e, &mut mesh, &mut input) else {
            panic!("the session goes on");
        };
        looks += 1;
        let sent: u32 = mesh.taken.iter().map(|(r, _)| r.w * r.h).sum();
        if sent == 1920 * 1080 {
            break;
        }
        assert_eq!(wait, MIN, "look {looks}");
        time += wait;
    }
    assert!(time < Duration::from_secs(1), "{looks} looks, {time:?}");
}

const PRESS: RemoteInput = RemoteInput::Button {
    x: 10,
    y: 20,
    button: Button::Left,
    down: true,
};
const CTRL: RemoteInput = RemoteInput::Key {
    code: 29,
    down: true,
};

#[test]
fn the_viewers_input_is_carried_out_in_order_with_the_next_picture() {
    let (mut e, screen) = rig(64, 64);
    let (mut mesh, mut input) = (Mesh::default(), VecDeque::new());
    let typed = RemoteInput::Text { character: 'ش' };
    let all = [RemoteInput::Move { x: 10, y: 20 }, PRESS, CTRL, typed];
    input.extend(all);
    look(&mut e, &mut mesh, &mut input);
    assert!(input.is_empty());
    assert_eq!(screen.looks(), 2, "begin and one look");
    assert_eq!(screen.done(), all);
}

#[test]
fn a_locked_screen_ends_the_session_and_nothing_is_carried_out() {
    let (mut e, screen) = rig(64, 64);
    let (mut mesh, mut input) = (Mesh::default(), VecDeque::new());
    input.push_back(CTRL);
    look(&mut e, &mut mesh, &mut input);
    screen.fail_next(ScreenError::Locked);
    input.extend([PRESS, RemoteInput::Text { character: '1' }]);
    assert_eq!(look(&mut e, &mut mesh, &mut input), Step::Locked);
    // Typing into the lock screen is impossible: the new events were not carried out.
    assert_eq!(input.len(), 2, "still waiting, never applied");
    assert_eq!(screen.done(), [CTRL]);
}

#[test]
fn a_screen_that_is_gone_ends_the_session() {
    let (mut e, screen) = rig(64, 64);
    let (mut mesh, mut input) = (Mesh::default(), VecDeque::new());
    screen.fail_next(ScreenError::Gone);
    assert_eq!(look(&mut e, &mut mesh, &mut input), Step::Gone);
}

#[test]
fn a_picture_of_a_new_size_is_announced_and_sent_whole() {
    let (mut e, screen) = rig(64, 64);
    let (mut mesh, mut input) = (Mesh::default(), VecDeque::new());
    look(&mut e, &mut mesh, &mut input);
    assert!(mesh.sizes.is_empty(), "the first size went out with begin");
    mesh.taken.clear();
    screen.resize(128, 70);
    assert_eq!(look(&mut e, &mut mesh, &mut input), Step::Wait(MIN));
    assert_eq!(mesh.sizes, [(128, 70)]);
    let sent: u32 = mesh.taken.iter().map(|(r, _)| r.w * r.h).sum();
    assert_eq!(sent, 128 * 70);
    // the mesh says the session is over: nothing more is sent
    mesh.taken.clear();
    mesh.over = true;
    screen.resize(64, 64);
    assert_eq!(look(&mut e, &mut mesh, &mut input), Step::Gone);
    assert!(mesh.taken.is_empty());
}
