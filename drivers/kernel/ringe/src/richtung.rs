//! The two directions of a sound card. A program opens the card's node to play, to record or for both; each direction
//! has one holder at a time and runs only while it is held – a microphone nobody listens to is off (found on the device
//! 25.12.2026: a USB microphone recorded from the second second after the start, for nobody).

/// Directions of a card: playing, recording, both or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dirs(u8);

impl Dirs {
    /// No direction.
    pub const NONE: Dirs = Dirs(0);
    /// The card plays.
    pub const PLAY: Dirs = Dirs(1);
    /// The card records.
    pub const RECORD: Dirs = Dirs(2);
    /// Both.
    pub const BOTH: Dirs = Dirs(3);

    /// What a node is opened for, by the access mode in the flags of `open`: `O_RDONLY` records, `O_WRONLY` plays.
    pub const fn of_open(flags: u64) -> Dirs {
        match flags & 3 {
            0 => Dirs::RECORD,
            1 => Dirs::PLAY,
            _ => Dirs::BOTH,
        }
    }

    /// Playing is one of them.
    pub const fn plays(self) -> bool {
        self.0 & 1 != 0
    }

    /// Recording is one of them.
    pub const fn records(self) -> bool {
        self.0 & 2 != 0
    }

    /// There is one at all.
    pub const fn any(self) -> bool {
        self.0 != 0
    }

    /// As bits (1 plays, 2 records), for an atomic variable and for a driver process.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// See [`Dirs::bits`]; other bits are dropped.
    pub const fn from_bits(bits: u8) -> Dirs {
        Dirs(bits & 3)
    }

    /// Those that are not in `other`.
    pub const fn without(self, other: Dirs) -> Dirs {
        Dirs(self.0 & !other.0)
    }

    /// Those that are in both.
    pub const fn shared(self, other: Dirs) -> Dirs {
        Dirs(self.0 & other.0)
    }

    /// Both together.
    pub const fn with(self, other: Dirs) -> Dirs {
        Dirs(self.0 | other.0)
    }

    /// Takes `more` too; `false` (and nothing taken) when somebody holds one of them.
    pub fn take(&mut self, more: Dirs) -> bool {
        if self.shared(more).any() {
            return false;
        }
        *self = self.with(more);
        true
    }

    /// Lets go of `back`.
    pub fn give(&mut self, back: Dirs) {
        *self = self.without(back);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_a_node_is_opened_names_the_directions() {
        assert_eq!(Dirs::of_open(0), Dirs::RECORD);
        assert_eq!(Dirs::of_open(0o4001), Dirs::PLAY, "O_WRONLY | O_NONBLOCK");
        assert_eq!(Dirs::of_open(2), Dirs::BOTH);
        assert!(Dirs::BOTH.plays() && Dirs::BOTH.records() && !Dirs::NONE.any());
        assert_eq!(Dirs::from_bits(Dirs::RECORD.bits() | 0x80), Dirs::RECORD);
    }

    #[test]
    fn a_direction_has_one_holder_and_the_other_one_stays_free() {
        let mut held = Dirs::NONE;
        assert!(held.take(Dirs::PLAY) && !held.records());
        assert!(!held.take(Dirs::PLAY), "somebody plays");
        assert!(
            !held.take(Dirs::BOTH),
            "half of it is no use to whoever wants both"
        );
        assert_eq!(held, Dirs::PLAY, "a refused one takes nothing");
        assert!(held.take(Dirs::RECORD));
        held.give(Dirs::PLAY);
        assert_eq!(held, Dirs::RECORD, "the microphone goes on");
        held.give(Dirs::BOTH);
        assert_eq!(held, Dirs::NONE);
        assert_eq!(Dirs::BOTH.without(Dirs::PLAY), Dirs::RECORD);
    }
}
