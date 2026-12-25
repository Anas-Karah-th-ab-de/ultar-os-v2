//! The keys of the screen reader: Ctrl+Alt with an arrow or a letter (Linux key codes, so the
//! place on the keyboard counts, not the layout). Super+Alt+S switches it on and off.

use ultar_surface::proto::Modifiers;

/// The modifiers whose keys are the reader's.
pub const MODIFIERS: Modifiers = Modifiers(Modifiers::CTRL | Modifiers::ALT);

/// What a key of the reader does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Super+Alt+S: on or off.
    Switch,
    /// Down: the next element.
    Next,
    /// Up: the element before.
    Previous,
    /// Home: the first element.
    First,
    /// End: the last element.
    Last,
    /// Right or left arrow: the next or previous character of the element; `true`: the one
    /// at the right.
    Side(bool),
    /// Enter or Space: operate the element.
    Press,
    /// A: read everything from here on.
    ReadOn,
    /// W: which window, and what has the focus.
    Where,
    /// R: say the last line again.
    Again,
    /// B: spell the element.
    Spell,
    /// Page up: faster.
    Faster,
    /// Page down: slower.
    Slower,
    /// H: the list of these keys.
    Help,
    /// Another key was pressed: what is being spoken is out of date.
    Other,
}

/// Every key with its Linux code; the texts of the help follow this order.
const KEYS: [(u16, Command); 16] = [
    (108, Command::Next),
    (103, Command::Previous),
    (106, Command::Side(true)),
    (105, Command::Side(false)),
    (102, Command::First),
    (107, Command::Last),
    (28, Command::Press),
    (57, Command::Press),
    (96, Command::Press),
    (30, Command::ReadOn),
    (17, Command::Where),
    (19, Command::Again),
    (48, Command::Spell),
    (104, Command::Faster),
    (109, Command::Slower),
    (35, Command::Help),
];

/// The command of a key the compositor sent (`None`: a key of the reader without a meaning).
pub fn command(code: u16, modifiers: Modifiers) -> Option<Command> {
    if code == 0 {
        return Some(Command::Other);
    }
    if modifiers.has(Modifiers::SUPER) {
        return Some(Command::Switch);
    }
    KEYS.iter().find(|(c, _)| *c == code).map(|(_, c)| *c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_one_meaning_each() {
        let own = MODIFIERS;
        assert_eq!(command(108, own), Some(Command::Next));
        assert_eq!(command(0, Modifiers::default()), Some(Command::Other));
        assert_eq!(command(16, own), None);
        let switch = Modifiers(Modifiers::SUPER | Modifiers::ALT);
        assert_eq!(command(31, switch), Some(Command::Switch));
        let mut codes: Vec<u16> = KEYS.iter().map(|(c, _)| *c).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), KEYS.len());
    }
}
