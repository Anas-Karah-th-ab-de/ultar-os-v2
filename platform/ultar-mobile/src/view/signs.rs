//! The signs of the system in the phone's quick settings (UI plan §3.3, rule R8): who uses
//! the camera, the microphone or the screen now – from the services that hand them out, the
//! marks themselves are the compositor's – each app with "Stop"; and the shield's line when
//! a check of the security overview needs the person. Nothing here is shown without a
//! report of the system behind it.

use super::home::small_wrap;
use super::Builder;
use crate::click::Click;
use crate::model::signs::{Sensor, User};
use crate::model::Mobile;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Card, Icon, Label, Text};

/// The icon and colour of a sensor's line (the colours of the marks).
fn mark(user: &User) -> (IconId, ColorRole) {
    match user.sensor {
        Sensor::Camera => (IconId::Video, ColorRole::Success),
        Sensor::Microphone => (IconId::Mic, ColorRole::Warning),
        Sensor::Screen => (IconId::ScreenShare, ColorRole::Info),
    }
}

/// The name the person knows, never a raw id: a known app's name, the title of its window,
/// a device's name as the mesh reports it, else "an app".
pub fn who(m: &Mobile, user: &User) -> Label {
    if !user.app {
        return Label::data(&user.name);
    }
    let id = crate::program::bus_map::shell_id(&user.name);
    if let Some(app) = m.app(&id) {
        return super::app_label(app);
    }
    match m
        .windows
        .iter()
        .rev()
        .find(|w| w.app == id && !w.title.is_empty())
    {
        Some(w) => Label::data(&w.title),
        None => Label::key("mobile.signs.an_app"),
    }
}

/// The section, when there is anything to say.
pub fn section(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    let users = m.status.signs.users();
    let attention = m.status.signs.attention();
    if users.is_empty() && !attention {
        return Ok(());
    }
    let flex = Flex::column()
        .gap(Space::S8)
        .padding(Padding::all(Space::S12));
    let card = b.add(parent, Card::new().flex(flex), Sizing::AUTO)?;
    for (i, user) in users.iter().enumerate() {
        let row = b.flex(
            card,
            Flex::row().gap(Space::S12).cross(CrossAlign::Center),
            Sizing::AUTO,
        )?;
        let (icon, role) = mark(user);
        b.add(row, Icon::new(icon).color(role), Sizing::AUTO)?;
        let name = who(m, user).resolve(b.ui.translator()).into_owned();
        let line = Label::key_with(user.sensor.key(), &[("who", &name)]);
        let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        b.add(row, Text::new(line).spec(spec), Sizing::grow(1))?;
        // (a service that listens, the helper, has no window to close and no view to end)
        let click = if user.app {
            Some(Click::StopSensor(i))
        } else {
            (user.sensor == Sensor::Screen).then_some(Click::ViewStop)
        };
        if let Some(click) = click {
            let stop = Button::new(Label::key("mobile.signs.stop")).variant(ButtonVariant::Quiet);
            b.click(row, stop, Sizing::AUTO, click)?;
        }
    }
    if attention {
        let row = b.flex(
            card,
            Flex::row().gap(Space::S12).cross(CrossAlign::Center),
            Sizing::AUTO,
        )?;
        let shield = Icon::new(IconId::Shield).color(ColorRole::Warning);
        b.add(row, shield, Sizing::AUTO)?;
        let col = b.flex(row, Flex::column(), Sizing::grow(1))?;
        let spec = TextSpec::new(TypeSize::S15)
            .weight(Weight::Semibold)
            .overflow(Overflow::Wrap);
        let title = Text::new(Label::key("mobile.signs.attention")).spec(spec);
        b.add(col, title, Sizing::AUTO)?;
        let hint = small_wrap(Label::key("mobile.signs.attention_hint"));
        b.add(col, hint, Sizing::AUTO)?;
        let open = Button::new(Label::key("mobile.signs.open")).variant(ButtonVariant::Quiet);
        b.click(row, open, Sizing::AUTO, Click::Security)?;
    }
    Ok(())
}
