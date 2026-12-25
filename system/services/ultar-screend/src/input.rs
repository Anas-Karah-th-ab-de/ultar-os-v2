//! The viewer's pointer, keys and text as the compositor takes them (`Request::ViewerInput`,
//! right `ui.remote-input`). The compositor carries them out itself: nothing while the
//! session is locked, in one window nothing outside of it, and everything held is let go
//! when this service's connection ends – for whatever reason.

use ultar_bus::messages::mesh_view::{Button, RemoteInput};
use ultar_surface::proto::ViewerInput;

const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;

const fn button_code(b: Button) -> u16 {
    match b {
        Button::Left => BTN_LEFT,
        Button::Right => BTN_RIGHT,
        Button::Middle => BTN_MIDDLE,
    }
}

/// What one event of the viewer is for the compositor, in order: a press or the wheel comes
/// with its place, which the pointer goes to first.
pub fn steps(input: RemoteInput) -> [Option<ViewerInput>; 2] {
    let at = |x, y| Some(ViewerInput::Move { x, y });
    match input {
        RemoteInput::Move { x, y } => [at(x, y), None],
        RemoteInput::Button { x, y, button, down } => {
            let code = button_code(button);
            [at(x, y), Some(ViewerInput::Button { code, down })]
        }
        RemoteInput::Wheel { x, y, lines } => [at(x, y), Some(ViewerInput::Wheel { lines })],
        RemoteInput::Key { code, down } => [Some(ViewerInput::Key { code, down }), None],
        RemoteInput::Text { character } => {
            [Some(ViewerInput::Text(character.to_string())), None]
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_press_and_the_wheel_go_to_their_place_first() {
        let (x, y) = (3, 4);
        let press = RemoteInput::Button {
            x,
            y,
            button: Button::Right,
            down: true,
        };
        let button = ViewerInput::Button {
            code: BTN_RIGHT,
            down: true,
        };
        let there = Some(ViewerInput::Move { x, y });
        assert_eq!(steps(press), [there.clone(), Some(button)]);
        let wheel = Some(ViewerInput::Wheel { lines: -2 });
        assert_eq!(
            steps(RemoteInput::Wheel { x, y, lines: -2 }),
            [there.clone(), wheel]
        );
        assert_eq!(steps(RemoteInput::Move { x, y }), [there, None]);
    }

    #[test]
    fn keys_stay_keys_and_text_stays_text() {
        let key = RemoteInput::Key {
            code: 28,
            down: false,
        };
        let same = ViewerInput::Key {
            code: 28,
            down: false,
        };
        assert_eq!(steps(key), [Some(same), None]);
        let letter = RemoteInput::Text { character: 'ش' };
        assert_eq!(steps(letter), [Some(ViewerInput::Text("ش".into())), None]);
    }
}
