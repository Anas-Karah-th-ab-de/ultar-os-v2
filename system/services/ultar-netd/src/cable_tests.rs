use super::*;
use crate::sign_in::frame_of;
use ultar_bus::messages::eap::{MasterKey, Said};

/// Answers every request, takes a success, and says so of a failure.
#[derive(Default)]
struct Player {
    begun: u32,
    ended: u32,
    silent: bool,
}

impl Helper for Player {
    fn begin(&mut self, _: &SignIn) -> Result<u32, SignInProblem> {
        if self.silent {
            return Err(SignInProblem::NoService);
        }
        self.begun += 1;
        Ok(self.begun)
    }
    fn packet(&mut self, _: u32, p: Vec<u8>) -> Said {
        match p[0] {
            1 => Said {
                answer: Some(vec![2, p[1], 0, 5, p[4]]),
                ..Said::default()
            },
            3 => Said {
                key: Some(MasterKey([1; 32])),
                ..Said::default()
            },
            _ => Said {
                problem: Some(SignInProblem::Refused),
                ..Said::default()
            },
        }
    }
    fn end(&mut self, _: u32) {
        self.ended += 1;
    }
}

const ASK: [u8; 5] = [1, 1, 0, 5, 1];
const YES: [u8; 4] = [3, 2, 0, 4];
const NO: [u8; 4] = [4, 2, 0, 4];

struct Rig {
    cable: Cable,
    h: Player,
    s: SignIn,
}

impl Rig {
    fn plugged() -> Rig {
        let mut r = Rig {
            cable: Cable::default(),
            h: Player::default(),
            s: SignIn::default(),
        };
        r.cable.link(true, &mut r.h, 0);
        r
    }
    fn says(&mut self, packet: &[u8], now: u64) -> Do {
        let f = frame_of(packet);
        self.cable.frame(&f, &self.s, &mut self.h, now)
    }
    fn tick(&mut self, now: u64) -> bool {
        let d = self.cable.tick(&mut self.h, now);
        assert!(!d.renew);
        d.send.is_some_and(|f| f == START_FRAME)
    }
    fn phase(&self) -> SignInPhase {
        self.cable.state().0
    }
}

#[test]
fn a_switch_that_asks_nothing_is_asked_three_times() {
    let mut r = Rig::plugged();
    let starts: Vec<u64> = (0..200).map(|i| i * 1000).filter(|t| r.tick(*t)).collect();
    assert_eq!(starts, [0, 5_000, 10_000]);
    assert_eq!(
        (r.phase(), r.cable.deadline()),
        (SignInPhase::Waiting, None)
    );
    // it may still begin by itself, later
    assert!(r.says(&ASK, 500_000).send.is_some());
    assert_eq!(r.phase(), SignInPhase::Working);
}

#[test]
fn let_in_means_a_new_address_once() {
    let mut r = Rig::plugged();
    assert!(r.tick(0));
    assert!(r.says(&ASK, 10).send.is_some());
    let done = r.says(&YES, 20);
    assert_eq!((done.renew, r.phase()), (true, SignInPhase::Done));
    assert_eq!(r.cable.deadline(), None);
    // the switch asks again after an hour: signed in all the time, the address stays
    assert!(r.says(&ASK, 3_600_000).send.is_some());
    assert_eq!(r.phase(), SignInPhase::Done);
    assert!(!r.says(&YES, 3_600_010).renew);
    assert_eq!(r.phase(), SignInPhase::Done);
}

#[test]
fn a_refused_sign_in_rests_longer_each_time() {
    let mut r = Rig::plugged();
    let mut now = 0;
    for rest in [60_000, 600_000, 1_200_000, 1_800_000, 1_800_000] {
        assert!(r.says(&ASK, now).send.is_some());
        r.says(&NO, now);
        assert_eq!(
            r.cable.state(),
            (SignInPhase::Failed, Some(SignInProblem::Refused))
        );
        // the switch keeps asking: no second wrong password before the rest is over
        assert_eq!(r.says(&ASK, now + rest - 1), Do::default());
        assert!(!r.tick(now + rest - 1) && r.tick(now + rest), "{rest}");
        now += rest;
    }
    assert_eq!(r.h.begun, 5);
    // another sign-in starts afresh
    r.cable.link(true, &mut r.h, now);
    assert!(r.tick(now) && r.cable.state().1.is_none());
}

#[test]
fn frames_that_begin_nothing() {
    let mut r = Rig::plugged();
    for p in [&YES[..], &NO] {
        assert_eq!(r.says(p, 5), Do::default());
    }
    assert_eq!(
        r.cable.frame(&[1, 3, 0, 0], &r.s, &mut r.h, 5),
        Do::default()
    );
    assert_eq!((r.phase(), r.h.begun), (SignInPhase::Waiting, 0));
}

#[test]
fn a_server_that_falls_silent_and_a_pulled_cable() {
    let mut r = Rig::plugged();
    r.says(&ASK, 0);
    assert!(!r.tick(29_999) && r.tick(30_000), "from the beginning");
    assert_eq!(r.h.ended, 1);
    r.says(&ASK, 31_000);
    r.cable.link(false, &mut r.h, 32_000);
    assert_eq!((r.h.ended, r.cable.deadline()), (2, None));
    r.h.silent = true;
    r.says(&ASK, 33_000);
    assert_eq!(r.cable.state().1, Some(SignInProblem::NoService));
}

/// The switch asks a device again that is let in, as it does every hour, and the server behind it
/// falls silent: the next question begins a new sign-in, the old one would answer nothing any more.
#[test]
fn a_server_that_falls_silent_while_asking_again_is_answered_the_next_time() {
    let mut r = Rig::plugged();
    r.says(&ASK, 0);
    r.says(&YES, 10);
    r.says(&ASK, 3_600_000);
    assert_eq!((r.h.begun, r.h.ended), (2, 0));
    assert!(r.tick(3_630_000), "it is asked to begin again");
    assert_eq!((r.phase(), r.h.ended), (SignInPhase::Done, 1));
    assert!(r.says(&ASK, 3_630_100).send.is_some());
    assert_eq!(r.h.begun, 3);
    assert!(!r.says(&YES, 3_630_200).renew);
}
