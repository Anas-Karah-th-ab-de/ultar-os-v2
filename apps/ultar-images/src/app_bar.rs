//! The viewer's bars: which commands stand where, and how much weight each one gets.
//!
//! The picture is the content, so the bars stay quiet: stepping through the folder is a
//! normal action (arrows in the wide bar), the view commands (zoom, turn) have no border, the zoom
//! is a sign with its word as the hint, and gold is left to the one main action of the text bar
//! (`app_text`). Commands that belong together stand closer
//! together than the groups do (4 inside a group, 12 between groups).
//!
//! A phone has three bars: the name with the two picture commands above the picture, and
//! below it, in reach of the thumb, the zoom and the two large stepping buttons.

use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{typography, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, IconButton, Label, Text};

use crate::app::{Command, ImagesApp};

impl ImagesApp {
    /// A bar as wide as the window.
    pub(crate) fn new_bar(&mut self) -> Result<NodeId, UiError> {
        let flex = Flex::row()
            .padding(Padding::all(Space::S8))
            .gap(Space::S12)
            .cross(CrossAlign::Center);
        let root = self.ui.root();
        self.ui.add_sized(root, flex, Sizing::AUTO)
    }

    /// A bar whose commands go on in another row where one has no room for them all.
    pub(crate) fn new_rows(&mut self) -> Result<NodeId, UiError> {
        let flex = Flex::row()
            .wrap()
            .padding(Padding::all(Space::S8))
            .gap(Space::S8);
        let root = self.ui.root();
        self.ui.add_sized(root, flex, Sizing::AUTO)
    }

    /// Commands that belong together; `grow`: the group takes the room left in its bar.
    pub(crate) fn group(&mut self, bar: NodeId, gap: Space, grow: bool) -> Result<NodeId, UiError> {
        let flex = Flex::row().gap(gap).cross(CrossAlign::Center);
        let sizing = if grow { Sizing::grow(1) } else { Sizing::AUTO };
        self.ui.add_sized(bar, flex, sizing)
    }

    /// One command's button. `sign`: a short sign instead of the word (the word is the hint).
    fn command_button(
        &mut self,
        parent: NodeId,
        command: Command,
        sign: Option<&str>,
        sizing: Sizing,
    ) -> Result<(), UiError> {
        let label = sign.map_or(Label::key(command.key()), Label::data);
        let variant = match command {
            Command::Prev | Command::Next | Command::Text | Command::More => ButtonVariant::Plain,
            _ => ButtonVariant::Quiet,
        };
        let reading = self.text.busy();
        let button = Button::new(label)
            .variant(variant)
            .toggled(command == Command::Text && reading);
        let node = self.ui.add_sized(parent, button, sizing)?;
        if sign.is_some() {
            self.ui.set_tooltip(node, Some(Label::key(command.key())))?;
        }
        self.ui.set_disabled(node, !self.enabled(command))?;
        self.buttons.push((node, command));
        Ok(())
    }

    /// The one button below the message of a window without a picture.
    pub(crate) fn state_button(&mut self, state: NodeId, command: Command) -> Result<(), UiError> {
        let variant = match command {
            Command::Open => ButtonVariant::Primary,
            _ => ButtonVariant::Plain,
        };
        let button = Button::new(Label::key(command.key())).variant(variant);
        let node = self.ui.add(state, button)?;
        self.buttons.push((node, command));
        Ok(())
    }

    /// The picture's name, on one line however long it is, and its place in the folder: beside
    /// it, on a phone below it. It takes the room the commands leave.
    fn title(&mut self, bar: NodeId, compact: bool) -> Result<(), UiError> {
        let flex = if compact {
            Flex::column().cross(CrossAlign::Stretch)
        } else {
            Flex::row().gap(Space::S8).cross(CrossAlign::Center)
        };
        let room = self.ui.add_sized(bar, flex, Sizing::grow(1))?;
        let Some((name, index, total)) = self.position() else {
            return Ok(());
        };
        let (name, index, total) = (name.to_owned(), index.to_string(), total.to_string());
        let one_line = |size| TextSpec::new(size).overflow(Overflow::Ellipsis);
        let name = Text::new(Label::name(&name)).spec(one_line(typography::BODY));
        let count = Label::key_with("images.count", &[("index", &index), ("count", &total)]);
        let count = Text::new(count).color(ColorRole::TextMuted);
        if compact {
            self.ui.add(room, name)?;
            self.ui.add(room, count.spec(one_line(TypeSize::S13)))?;
        } else {
            self.ui.add_sized(room, name, Sizing::grow(1))?;
            self.ui.add(room, count)?;
        }
        Ok(())
    }

    /// A command as a sign: the arrows of the wide bar, which point the way the line runs, and
    /// "More" on a phone.
    fn sign_button(&mut self, parent: NodeId, command: Command) -> Result<(), UiError> {
        let icon = match command {
            Command::Prev => IconId::Back,
            Command::Next => IconId::Forward,
            _ => IconId::More,
        };
        let button = IconButton::new(icon, Label::key(command.key()));
        let node = self.ui.add(parent, button)?;
        self.ui.set_disabled(node, !self.enabled(command))?;
        self.buttons.push((node, command));
        Ok(())
    }

    fn percent(&self) -> Option<String> {
        let (size, area) = (self.size()?, self.area_seen?);
        Some(format!(
            "{} %",
            (self.view.scale(size, area) * 100.0).round()
        ))
    }

    /// The one bar of a wide window: stepping and the name at the start, the view at the end.
    pub(crate) fn wide_bar(&mut self) -> Result<(), UiError> {
        let bar = self.new_bar()?;
        let step = self.group(bar, Space::S4, false)?;
        self.sign_button(step, Command::Prev)?;
        self.sign_button(step, Command::Next)?;
        self.title(bar, false)?;
        let zoom = self.group(bar, Space::S4, false)?;
        self.command_button(zoom, Command::ZoomOut, Some("−"), Sizing::AUTO)?;
        if let Some(percent) = self.percent() {
            let text = Text::new(Label::data(&percent)).color(ColorRole::TextMuted);
            self.ui.add(zoom, text)?;
        }
        self.command_button(zoom, Command::ZoomIn, Some("+"), Sizing::AUTO)?;
        self.command_button(zoom, Command::Fit, None, Sizing::AUTO)?;
        self.command_button(zoom, Command::Actual, Some("1:1"), Sizing::AUTO)?;
        self.command_button(bar, Command::Turn, None, Sizing::AUTO)?;
        self.command_button(bar, Command::Text, None, Sizing::AUTO)?;
        self.command_button(bar, Command::More, None, Sizing::AUTO)
    }

    /// A phone's bar above the picture: the name, and the two commands on the picture.
    pub(crate) fn phone_top(&mut self) -> Result<(), UiError> {
        let bar = self.new_bar()?;
        self.title(bar, true)?;
        let edit = self.group(bar, Space::S4, false)?;
        self.command_button(edit, Command::Turn, None, Sizing::AUTO)?;
        self.command_button(edit, Command::Text, None, Sizing::AUTO)?;
        self.sign_button(edit, Command::More)
    }

    /// A phone's bars below the picture: the zoom as signs, then stepping, each as wide as
    /// the window allows.
    pub(crate) fn phone_bars(&mut self) -> Result<(), UiError> {
        let zoom = self.new_bar()?;
        self.command_button(zoom, Command::ZoomOut, Some("−"), Sizing::grow(1))?;
        self.command_button(zoom, Command::ZoomIn, Some("+"), Sizing::grow(1))?;
        self.command_button(zoom, Command::Fit, None, Sizing::grow(2))?;
        self.command_button(zoom, Command::Actual, Some("1:1"), Sizing::grow(1))?;
        let step = self.new_bar()?;
        self.command_button(step, Command::Prev, None, Sizing::grow(1))?;
        self.command_button(step, Command::Next, None, Sizing::grow(1))
    }
}
