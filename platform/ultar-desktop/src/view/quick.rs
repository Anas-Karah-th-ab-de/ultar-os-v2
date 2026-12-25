//! The quick settings sheet (board QuickSettings): tiles in two columns, volume and
//! brightness, and a footer with the battery and the actions (screenshot, settings, lock,
//! power). A second page lists the three power modes. Only what the device can do is shown
//! (UI-UMBAU B10): a tile whose hardware is there but whose service is not running says so
//! in short on its state line and in full as its tooltip; a slider appears with its device
//! and writes its value; every footer button has its name as tooltip.

use super::geometry::{self, Placement, QUICK_WIDTH};
use super::{Look, Target, View};
use crate::model::quick::{self, Avail, PowerMode, Tile};
use crate::model::services::Services;
use crate::model::{Desktop, QuickPage};
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{size, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Brick, BrickKind, Button, ButtonVariant, Icon, IconButton, Label, RadioGroup, Slider,
    SplitTile, Text,
};

/// Builds the quick settings for a screen; returns the view and where its surface goes.
pub fn build(
    d: &Desktop,
    page: QuickPage,
    look: Look,
    screen: Size,
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    super::card_sheet(
        look,
        screen,
        QUICK_WIDTH,
        tr,
        geometry::sheet,
        |view, card| match page {
            QuickPage::Tiles => tiles_page(view, card, d),
            QuickPage::PowerModes => modes_page(view, card, d),
            QuickPage::Bluetooth => super::bluetooth::page(view, card, d),
            QuickPage::Wifi => super::wifi::page(view, card, d),
            QuickPage::WifiJoin => super::wifi::join(view, card, d),
            QuickPage::Vpn => super::wifi::vpn_page(view, card, d),
            QuickPage::Mesh => super::mesh_list::page(view, card, d),
            QuickPage::Sound => super::sound::page(view, card, d),
        },
    )
}

fn tiles_page(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    let grid = view.ui.add(card, Flex::column().gap(Space::S8))?;
    let tiles = quick::tiles(&d.presence, &d.values, &d.svc);
    for pair in tiles.chunks(2) {
        let row = view.ui.add(grid, Flex::row().gap(Space::S8))?;
        for tile in pair {
            add_tile(view, row, tile, &d.svc)?;
        }
        if pair.len() == 1 {
            // The grid keeps two columns (board: `grid-template-columns: 1fr 1fr`).
            view.ui.add_sized(row, Flex::row(), Sizing::grow(1))?;
        }
    }
    sliders(view, card, d)?;
    footer(view, card, d)
}

fn add_tile(view: &mut View, row: NodeId, tile: &Tile, svc: &Services) -> Result<(), UiError> {
    let state = match (tile.avail, quick::tile_data(tile, svc)) {
        (Avail::Disabled(reason), _) => Label::key(quick::short_reason(reason)),
        (Avail::Ready, Some(data)) => Label::name(&data),
        (Avail::Ready, None) => Label::key(tile.detail),
    };
    let name = Label::key(tile.id.name_key());
    let mut split = SplitTile::new(tile.id.icon(), name, state, tile.on);
    if tile.id.has_list() {
        split = split.more(Label::key(format!("{}.choose", tile.id.name_key())));
    }
    if matches!(tile.avail, Avail::Disabled(_)) {
        split = split.unavailable();
    }
    let nodes = split.add(&mut view.ui, row)?;
    view.mark(nodes.toggle, Target::Tile(tile.id));
    // A tile that cannot switch now stays operable: a click opens its page or its place
    // in Settings, where the reason is shown (its tooltip names it too).
    if let Avail::Disabled(reason) = tile.avail {
        view.ui
            .set_tooltip(nodes.toggle, Some(Label::key(reason)))?;
    }
    if let Some(id) = nodes.more {
        view.mark(id, Target::TileMore(tile.id));
        // The arrow always opens the page; the page says what is missing.
        let reason = match tile.avail {
            Avail::Disabled(reason) => Some(reason),
            Avail::Ready => quick::list_reason(tile.id, svc),
        };
        if let Some(reason) = reason {
            view.ui.set_tooltip(id, Some(Label::key(reason)))?;
        }
    }
    Ok(())
}

pub(super) fn slider_row(
    view: &mut View,
    card: NodeId,
    icon: IconId,
    slider: Slider,
) -> Result<NodeId, UiError> {
    let row = view
        .ui
        .add(card, Flex::row().gap(Space::S12).cross(CrossAlign::Center))?;
    view.ui
        .add(row, Icon::new(icon).color(ColorRole::TextMuted))?;
    view.ui.add_sized(row, slider, Sizing::grow(1))
}

fn sliders(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    // Only with a sound device: its real level (a device without a volume of its own: no
    // value claimed, the reason as tooltip; never a 0 % that is no value).
    if let Some(audio) = d.svc.audio.as_ref().filter(|a| a.present) {
        volume_row(view, card, audio, d, true)?;
    }
    // Only with a display the settings know: its brightness (settings not answering: shown
    // with its value, disabled with the reason).
    if let Some(level) = d.values.brightness {
        let brightness = Slider::new(Label::key("desk.qs.brightness"), 0.0, 100.0, 5.0)
            .value(f32::from(level.min(100)));
        let id = slider_row(view, card, IconId::Sun, brightness)?;
        view.mark(id, Target::Brightness);
        if !d.presence.settings {
            view.ui.set_disabled(id, true)?;
            view.ui
                .set_tooltip(id, Some(Label::key("desk.reason.no_settings")))?;
        }
        if let Some(row) = view.ui.parent(id) {
            let pad = Sizing::width(size::TARGET_POINTER_MIN).with_height(size::TARGET_POINTER_MIN);
            view.ui.add_sized(row, Flex::row(), pad)?;
        }
    }
    Ok(())
}

pub(super) fn volume_row(
    view: &mut View,
    card: NodeId,
    audio: &ultar_bus::messages::audio::AudioState,
    d: &Desktop,
    with_output: bool,
) -> Result<(), UiError> {
    let volume = Slider::new(Label::key("desk.qs.volume"), 0.0, 100.0, 5.0);
    let volume = match volume_reason(d) {
        None => volume.value(f32::from(audio.volume_percent.min(100))),
        Some(_) => volume.unknown(),
    };
    let id = slider_row(view, card, IconId::Volume, volume)?;
    view.mark(id, Target::Volume);
    if let Some(reason) = volume_reason(d) {
        view.ui.set_disabled(id, true)?;
        view.ui.set_tooltip(id, Some(Label::key(reason)))?;
    }
    if let Some(row) = view.ui.parent(id).filter(|_| with_output) {
        let name = Label::key("desk.qs.output");
        let out = IconButton::new(IconId::Speaker, name.clone());
        let out = view.ui.add(row, out)?;
        view.mark(out, Target::Output);
        let tip = output_reason(d).map_or(name, Label::key);
        if output_reason(d).is_some() {
            view.ui.set_disabled(out, true)?;
        }
        view.ui.set_tooltip(out, Some(tip))?;
    }
    Ok(())
}

/// Why the volume cannot be set: no audio service, no device, or a device without a volume.
fn volume_reason(d: &Desktop) -> Option<&'static str> {
    match &d.svc.audio {
        None => Some("desk.reason.no_service"),
        Some(a) if !a.present => Some("desk.reason.no_audio_device"),
        Some(a) if !a.has_volume => Some("desk.reason.no_volume"),
        Some(_) => None,
    }
}

/// Why no output can be chosen: no audio service or no device.
fn output_reason(d: &Desktop) -> Option<&'static str> {
    match &d.svc.audio {
        None => Some("desk.reason.no_service"),
        Some(a) if !a.present => Some("desk.reason.no_audio_device"),
        Some(_) => None,
    }
}

fn footer(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    view.ui
        .add(card, Brick::new(BrickKind::Rule, Label::data("")))?;
    let row = if d.values.battery.is_some() {
        let flex = Flex::row()
            .main(MainAlign::SpaceBetween)
            .cross(CrossAlign::Center);
        view.ui.add(card, flex)?
    } else {
        card
    };
    if let Some((percent, _)) = d.values.battery {
        let label = Label::key_with("desk.qs.battery", &[("percent", &percent.to_string())]);
        let b = Button::new(label)
            .variant(ButtonVariant::Quiet)
            .icon(IconId::Battery);
        let id = view.ui.add(row, b)?;
        view.mark(id, Target::Battery);
    }
    // Without a battery there is nothing to put beside the further buttons: they join the
    // row of actions instead of standing alone in a row of their own.
    let battery = d.values.battery.is_some();
    if battery {
        let extra = view.ui.add(row, Flex::row().gap(Space::S4))?;
        extra_actions(view, extra, d, false)?;
    }
    // The row of actions, each with its name under its symbol (UI plan §3.4).
    let actions = view.ui.add(card, Flex::row().gap(Space::S4))?;
    let items = [
        (
            IconId::Gear,
            "desk.qs.settings",
            Target::Settings,
            (!d.presence.launcher).then_some("desk.reason.no_launcher"),
        ),
        (IconId::Lock, "desk.qs.lock", Target::Lock, None),
        (
            IconId::Shot,
            "desk.qs.shot",
            Target::Screenshot,
            (!d.presence.bus).then_some("desk.reason.no_service"),
        ),
        (IconId::Power, "desk.qs.power", Target::Power, None),
    ];
    for (icon, key, target, reason) in items {
        let button = Button::new(Label::key(key))
            .variant(ButtonVariant::Quiet)
            .icon(icon)
            .tile();
        let id = view.ui.add_sized(actions, button, Sizing::grow(1))?;
        view.mark(id, target);
        named_button(view, id, key, reason)?;
    }
    if !battery {
        extra_actions(view, actions, d, true)?;
    }
    Ok(())
}

/// A footer button's tooltip: its name, or why it cannot be used (then disabled).
fn named_button(
    view: &mut View,
    id: NodeId,
    key: &'static str,
    reason: Option<&'static str>,
) -> Result<(), UiError> {
    if reason.is_some() {
        view.ui.set_disabled(id, true)?;
    }
    view.ui
        .set_tooltip(id, Some(Label::key(reason.unwrap_or(key))))
}

/// The further footer buttons: the assistant (always – while the helper is off its sheet
/// says so and leads to its settings) and
/// the accessibility button (while `accessibility.show_in_bar` is on). The
/// accessibility button opens Settings > Accessibility; without the launcher it
/// is disabled with the reason, like the Settings button beside it.
fn extra_actions(
    view: &mut View,
    actions: NodeId,
    d: &Desktop,
    tiles: bool,
) -> Result<(), UiError> {
    let add = |view: &mut View, icon: IconId, key: &'static str| -> Result<NodeId, UiError> {
        if tiles {
            let button = Button::new(Label::key(key))
                .variant(ButtonVariant::Quiet)
                .icon(icon)
                .tile();
            view.ui.add_sized(actions, button, Sizing::grow(1))
        } else {
            view.ui.add(actions, IconButton::new(icon, Label::key(key)))
        }
    };
    let id = add(view, IconId::Spark, "desk.qs.assistant")?;
    view.mark(id, Target::Assistant);
    named_button(view, id, "desk.qs.assistant", None)?;
    if d.values.show_in_bar {
        let id = add(view, IconId::Access, "desk.qs.access")?;
        view.mark(id, Target::AccessSettings);
        let reason = (!d.presence.launcher).then_some("desk.reason.no_launcher");
        named_button(view, id, "desk.qs.access", reason)?;
    }
    Ok(())
}

fn modes_page(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    let head = view
        .ui
        .add(card, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    let back = view.ui.add(
        head,
        IconButton::new(IconId::Back, Label::key("desk.qs.back")),
    )?;
    view.mark(back, Target::QuickBack);
    view.ui
        .add(head, Text::new(Label::key("desk.qs.power_mode")))?;
    let options = PowerMode::ALL
        .iter()
        .map(|m| Label::key(format!("desk.power.{}", m.word())))
        .collect();
    let current = PowerMode::ALL
        .iter()
        .position(|m| *m == d.values.power)
        .unwrap_or(1);
    let group = RadioGroup::new(Label::key("desk.qs.power_mode"), options).selected(current);
    let id = view.ui.add(card, group)?;
    view.mark(id, Target::PowerModeChoice(d.values.power));
    if d.values.saves_itself() {
        let why = Text::new(Label::key("desk.power.saves_itself.why"));
        let why = why.spec(TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap));
        view.ui.add(card, why.color(ColorRole::TextMuted))?;
    }
    if !d.presence.settings {
        // The modes are shown; choosing one needs the settings service.
        view.ui
            .add(card, Text::new(Label::key("desk.reason.no_settings")))?;
        view.ui.set_disabled(id, true)?;
        view.ui
            .set_tooltip(id, Some(Label::key("desk.reason.no_settings")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;
    use ultar_ui::tokens::ThemeKind;

    fn tiles(d: &Desktop) -> View {
        let tr = crate::i18n::translator(Lang::En).unwrap();
        let look = Look::new(Lang::En, ThemeKind::Dark);
        let (view, _) = build(d, QuickPage::Tiles, look, Size::new(420.0, 760.0), &tr).unwrap();
        view
    }

    #[test]
    fn the_accessibility_button_follows_show_in_bar() {
        let mut d = Desktop::new(Lang::En);
        d.presence.settings = true;
        d.presence.launcher = true;
        // Off (the default): no button.
        assert!(tiles(&d).node(&Target::AccessSettings).is_none());
        // On: the button is there and operable.
        d.values.show_in_bar = true;
        let view = tiles(&d);
        let node = view.node(&Target::AccessSettings).expect("button");
        assert!(!view.ui.is_disabled(node));
        // Without the launcher it is disabled with the reason (like Settings).
        d.presence.launcher = false;
        let view = tiles(&d);
        let node = view.node(&Target::AccessSettings).expect("button");
        assert!(view.ui.is_disabled(node));
    }

    /// At a low battery the device saves by itself (`power.state`): the tile and the page say so,
    /// the person's choice stays marked.
    #[test]
    fn the_energy_tile_says_when_the_device_saves_by_itself() {
        let mut d = Desktop::new(Lang::En);
        d.presence.settings = true;
        d.values.saving = true;
        let look = Look::new(Lang::En, ThemeKind::Dark);
        let tr = crate::i18n::translator(Lang::En).unwrap();
        let says = |d: &Desktop, key: &str| {
            let size = Size::new(420.0, 760.0);
            let (mut view, _) = build(d, QuickPage::PowerModes, look, size, &tr).unwrap();
            let wanted = Label::key(key);
            let tree = view.ui.a11y_tree();
            tree.iter().any(|n| n.name.as_ref() == Some(&wanted))
        };
        let why = "desk.power.saves_itself.why";
        assert!(d.values.saves_itself() && says(&d, why));
        d.values.power = PowerMode::Saver;
        assert!(
            !d.values.saves_itself() && !says(&d, why),
            "the person chose to save"
        );
        (d.values.power, d.values.saving) = (PowerMode::Balanced, false);
        assert!(!says(&d, why));
    }

    #[test]
    fn footer_buttons_are_named_and_sliders_need_their_device() {
        let mut d = Desktop::new(Lang::En);
        d.presence.settings = true;
        d.presence.launcher = true;
        d.presence.bus = true;
        let view = tiles(&d);
        for t in [
            Target::Screenshot,
            Target::Settings,
            Target::Lock,
            Target::Power,
            Target::Assistant,
        ] {
            let node = view.node(&t).expect("footer button");
            assert!(view.ui.tooltip(node).is_some(), "{t:?} has no tooltip");
        }
        // No sound device, no display setting: no slider at all (B10).
        assert!(view.node(&Target::Volume).is_none());
        assert!(view.node(&Target::Output).is_none());
        assert!(view.node(&Target::Brightness).is_none());
        d.values.brightness = Some(60);
        let view = tiles(&d);
        assert!(view.node(&Target::Brightness).is_some());
    }
}
