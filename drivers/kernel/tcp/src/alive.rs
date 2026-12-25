//! Whether anybody is still there (keep-alive, RFC 9293 §3.8.4), and how long data may stay without
//! an answer (`TCP_USER_TIMEOUT`, RFC 5482), with the numbers and the behaviour of Linux. A program
//! asks for it on its own connection. One that does not keeps a peer that lost its power for ever.

/// What a program sets and reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// `SO_KEEPALIVE`
    On,
    /// `TCP_KEEPIDLE`: seconds of silence before the first question
    Idle,
    /// `TCP_KEEPINTVL`: seconds between two questions
    Every,
    /// `TCP_KEEPCNT`: questions without an answer that end the connection
    Count,
    /// `TCP_USER_TIMEOUT`: milliseconds; 0: the stack's own limits hold
    Limit,
}

impl Wish {
    /// The option `opt` of `level` (`SOL_SOCKET`, `IPPROTO_TCP`); `None`: another one.
    pub fn of(level: u64, opt: u64) -> Option<Wish> {
        match (level, opt) {
            (1, 9) => Some(Wish::On),
            (6, 4) => Some(Wish::Idle),
            (6, 5) => Some(Wish::Every),
            (6, 6) => Some(Wish::Count),
            (6, 18) => Some(Wish::Limit),
            _ => None,
        }
    }
}

/// What is to do for a connection with nothing in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Nothing,
    /// an empty segment one before the next byte goes out: the peer answers where it stands
    Ask,
    /// nobody answers: the connection ends
    End,
}

/// The wishes of one connection, and its clocks in ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alive {
    on: bool,
    idle: u32,
    every: u32,
    count: u32,
    limit: u32,
    /// when something of the connection came in last
    heard: u64,
    /// questions since then, and when the last one went out
    asked: u32,
    last: u64,
    /// when the oldest data in flight went out for the first time
    since: u64,
}

impl Default for Alive {
    fn default() -> Alive {
        let (idle, every, count) = (7200, 75, 9);
        Alive { on: false, idle, every, count, limit: 0, heard: 0, asked: 0, last: 0, since: 0 }
    }
}

impl Alive {
    /// A program wishes `value` at `now`. `false`: no value Linux takes (`EINVAL`).
    pub fn set(&mut self, wish: Wish, value: i32, now: u64) -> bool {
        let (range, place) = match wish {
            Wish::On => {
                if value != 0 && !self.on {
                    self.hears(now); // (the silence counts from here on)
                }
                self.on = value != 0;
                return true;
            }
            Wish::Idle => (1..=32_767, &mut self.idle),
            Wish::Every => (1..=32_767, &mut self.every),
            Wish::Count => (1..=127, &mut self.count),
            Wish::Limit => (0..=i32::MAX, &mut self.limit),
        };
        let fits = range.contains(&value);
        if fits {
            *place = value as u32;
        }
        fits
    }

    /// The value that holds.
    pub fn get(&self, wish: Wish) -> i32 {
        let value = match wish {
            Wish::On => u32::from(self.on),
            Wish::Idle => self.idle,
            Wish::Every => self.every,
            Wish::Count => self.count,
            Wish::Limit => self.limit,
        };
        value as i32
    }

    /// What a new connection takes over from its listener.
    pub fn child(&self, now: u64) -> Alive {
        Alive { heard: now, asked: 0, ..*self }
    }

    /// Something of the connection came in.
    pub fn hears(&mut self, now: u64) {
        (self.heard, self.asked) = (now, 0);
    }

    /// Nothing is in flight at `now`: what is due. A question counts as asked.
    pub fn quiet(&mut self, now: u64) -> Due {
        let silent = now.saturating_sub(self.heard);
        let waits = self.asked > 0 && now < self.last + u64::from(self.every) * 1000;
        if !self.on || silent < u64::from(self.idle) * 1000 || waits {
            return Due::Nothing;
        }
        // (a user timeout alone says when it is over, but not before the first question)
        let over = match self.limit {
            0 => self.asked >= self.count,
            ms => self.asked > 0 && silent >= u64::from(ms),
        };
        if over {
            return Due::End;
        }
        (self.asked, self.last) = (self.asked + 1, now);
        Due::Ask
    }

    /// The timer of data in flight, sent at `sent`, runs out for the first time.
    pub fn waits(&mut self, sent: u64) {
        self.since = sent;
    }

    /// Whether the program's limit says when data in flight is given up, not the stack's count.
    pub fn limits(&self) -> bool {
        self.limit > 0
    }

    /// Whether data in flight, repeated `tries` times, has waited as long as the program allows.
    pub fn over(&self, now: u64, tries: u32) -> bool {
        self.limits() && tries > 0 && now.saturating_sub(self.since) >= u64::from(self.limit)
    }
}
