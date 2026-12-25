//! The player's bars. Above: the file's name and its place in the folder. Below, in reach of
//! the thumb: where the file stands (time and slider), then the commands, centred, with play
//! and pause as the one main action (gold); stepping and jumping stay quiet.

use crate::app::{Command, MediaApp};
use ultar_playback::player::Status;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, IconButton, Label, Slider, Text};

impl MediaApp {
    pub(crate) fn bar(&mut self, flex: Flex, gap: Space) -> Result<NodeId, UiError> {
        let flex = flex
            .padding(Padding::symmetric(Space::S12, Space::S8))
            .gap(gap)
            .cross(CrossAlign::Center);
        let column = self.column();
        self.ui.add_sized(column, flex, Sizing::AUTO)
    }

    /// The file's name and its place among the media files of its folder.
    pub(crate) fn title_bar(&mut self) -> Result<(), UiError> {
        let Some((name, index, total)) = self.position() else {
            return Ok(());
        };
        let (name, index, total) = (name.to_owned(), index.to_string(), total.to_string());
        let bar = self.bar(Flex::row(), Space::S12)?;
        self.ui
            .add_sized(bar, Text::new(Label::name(&name)), Sizing::grow(1))?;
        let count = Label::key_with("media.count", &[("index", &index), ("count", &total)]);
        self.ui
            .add(bar, Text::new(count).color(ColorRole::TextMuted))?;
        Ok(())
    }

    /// The line of the subtitles, centred below the picture. The bar is there whenever the
    /// video has subtitles (also between two lines), so that the picture does not jump.
    pub(crate) fn subtitle_bar(&mut self) -> Result<(), UiError> {
        if self.subs.cues.is_empty() {
            return Ok(());
        }
        let text = self.subtitle().unwrap_or("").to_owned();
        let bar = self.bar(Flex::row().main(MainAlign::Center), Space::S8)?;
        self.nodes.subtitle = Some(self.ui.add(bar, Text::new(Label::data(&text)))?);
        Ok(())
    }

    /// The time played and, when the length is known, the slider to move in the file.
    pub(crate) fn seek_bar(&mut self) -> Result<(), UiError> {
        let (Some(text), Some((now, length))) = (self.time_text(), self.time()) else {
            return Ok(());
        };
        let bar = self.bar(Flex::row(), Space::S12)?;
        let time = Text::new(Label::data(&text)).color(ColorRole::TextMuted);
        self.nodes.time = Some(self.ui.add(bar, time)?);
        if let Some(length) = length.filter(|l| !l.is_zero()) {
            // the slider writes the share played beside its track; the time stands before it
            let slider = Slider::new(Label::key("media.position"), 0.0, length.as_secs_f32(), 5.0)
                .value(now.as_secs_f32());
            let node = self.ui.add_sized(bar, slider, Sizing::grow(1))?;
            self.ui.set_disabled(node, !self.enabled(Command::Toggle))?;
            self.nodes.slider = Some(node);
        }
        Ok(())
    }

    /// The commands, centred: previous, back, play or pause, forward, next.
    pub(crate) fn command_bar(&mut self) -> Result<(), UiError> {
        // 8 between the commands: the five of them fit a phone's width in every language
        let bar = self.bar(Flex::row().main(MainAlign::Center), Space::S8)?;
        // The bar follows the line (Arabic: the previous file at the right), and so do the two
        // track signs: the toolkit does not turn them by itself, so each takes the other's.
        let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
        let (prev, next) = if rtl {
            (IconId::Next, IconId::Prev)
        } else {
            (IconId::Prev, IconId::Next)
        };
        for command in Command::ALL {
            let node = match command {
                // the tools of the boards MediaVideo/MediaMusic are built by `app_tools`
                Command::Mute
                | Command::Subtitles
                | Command::Fullscreen
                | Command::List
                | Command::Shuffle
                | Command::Repeat
                | Command::Save
                | Command::SaveName
                | Command::SaveCancel
                | Command::Open => continue,
                Command::Prev => self.icon(bar, prev, "media.prev")?,
                Command::Next => self.icon(bar, next, "media.next")?,
                Command::Back => self.jump(bar, "−10", "media.back")?,
                Command::Forward => self.jump(bar, "+10", "media.forward")?,
                Command::Toggle => {
                    let (icon, key) = match self.status() {
                        Some(Status::Playing) => (IconId::Pause, "media.pause"),
                        Some(Status::Ended) => (IconId::Play, "media.again"),
                        _ => (IconId::Play, "media.play"),
                    };
                    let button = Button::new(Label::key(key))
                        .icon(icon)
                        .variant(ButtonVariant::Primary);
                    self.ui.add(bar, button)?
                }
            };
            self.ui.set_disabled(node, !self.enabled(command))?;
            self.nodes.buttons.push((node, command));
        }
        Ok(())
    }

    pub(crate) fn icon(
        &mut self,
        bar: NodeId,
        icon: IconId,
        name: &str,
    ) -> Result<NodeId, UiError> {
        self.ui.add(bar, IconButton::new(icon, Label::key(name)))
    }

    /// A jump of ten seconds: the sign in the button, the words as its hint.
    fn jump(&mut self, bar: NodeId, sign: &str, name: &str) -> Result<NodeId, UiError> {
        let button = Button::new(Label::data(sign)).variant(ButtonVariant::Quiet);
        let node = self.ui.add(bar, button)?;
        self.ui.set_tooltip(node, Some(Label::key(name)))?;
        Ok(node)
    }
}
