//! The tools below the commands (boards MediaVideo, MediaMusic, MediaPicturesPhone): random
//! order, repeating, the loudness of the app, the subtitles, the play list, the full screen.

use crate::app::{Command, MediaApp};
use crate::playlist::Repeat;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::{ColorRole, SizeClass, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, IconButton, Label, Slider};

/// Steps of the volume slider (per cent).
const VOLUME_STEP: f32 = 5.0;
/// Width of the volume slider.
const VOLUME_WIDTH: f32 = 160.0;

impl MediaApp {
    /// The tools, centred. A wide window has the words of what is on or off in the buttons. In a
    /// narrower one the signs stand alone, in two groups: on a phone one lies below the other.
    pub(crate) fn tool_bar(&mut self) -> Result<(), UiError> {
        let short = SizeClass::for_width(self.width()) != SizeClass::Wide;
        let bar = self.bar(Flex::row().wrap().main(MainAlign::Center), Space::S8)?;
        let (loud, rest) = if short {
            let group = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
            (self.ui.add(bar, group)?, self.ui.add(bar, group)?)
        } else {
            (bar, bar)
        };
        self.toggle(rest, Command::Shuffle, short)?;
        self.toggle(rest, Command::Repeat, short)?;
        self.toggle(loud, Command::Mute, short)?;
        let volume = Slider::new(Label::key("media.volume"), 0.0, 100.0, VOLUME_STEP)
            .value((self.sound.volume * 100.0).round())
            .bare();
        let width = Sizing::width(VOLUME_WIDTH);
        let volume = self.ui.add_sized(loud, volume, width)?;
        self.ui.set_disabled(volume, self.sound.muted)?;
        self.nodes.volume = Some(volume);
        let full = if self.sound.fullscreen {
            "media.fullscreen.leave"
        } else {
            "media.fullscreen"
        };
        for (command, icon, key) in [
            (Command::Subtitles, IconId::Subtitles, "media.subtitles"),
            (Command::List, IconId::Apps, "media.list"),
            (Command::Fullscreen, IconId::Max, full),
        ] {
            let node = self.icon(rest, icon, key)?;
            self.ui.set_disabled(node, !self.enabled(command))?;
            self.nodes.buttons.push((node, command));
        }
        Ok(())
    }

    /// A command that is on or off: its words in the button, or the sign alone (`short`; the words
    /// are its hint), with a second sign beside it while it is on.
    fn toggle(&mut self, bar: NodeId, command: Command, short: bool) -> Result<(), UiError> {
        let list = &self.listing.list;
        let (icon, key, on) = match command {
            Command::Shuffle if list.shuffle => {
                (IconId::Shuffle, "media.shuffle.on", Some(IconId::Check))
            }
            Command::Shuffle => (IconId::Shuffle, "media.shuffle.off", None),
            Command::Repeat => match list.repeat {
                Repeat::Off => (IconId::Repeat, "media.repeat.off", None),
                Repeat::List => (IconId::Repeat, "media.repeat.list", Some(IconId::Check)),
                Repeat::One => (IconId::Repeat, "media.repeat.one", Some(IconId::Media)),
            },
            _ if self.sound.muted => (IconId::Volume, "media.unmute", Some(IconId::Close)),
            _ => (IconId::Volume, "media.mute", None),
        };
        let name = Label::key(key);
        let node = if short {
            let mut sign = IconButton::new(icon, name);
            if let Some(second) = on {
                sign = sign.status(second, ColorRole::AccentText);
            }
            self.ui.add(bar, sign)?
        } else {
            let button = Button::new(name).icon(icon).toggled(on.is_some());
            self.ui.add(bar, button)?
        };
        self.nodes.buttons.push((node, command));
        Ok(())
    }
}
