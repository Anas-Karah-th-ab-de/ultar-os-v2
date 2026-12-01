//! Pages without a board of their own: a `settingsd` panel as rows (switches, choices, sliders
//! and text fields), an area no service offers, and Displays > Night light.

use super::{k, muted, title, Cx};
use crate::action::Act;
use crate::areas::AREAS;
use crate::i18n::label;
use ultar_bus::messages::settings::{ItemInfo, ItemKind, SettingValue};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Card, EmptyState, IconButton, InfoBar, Label, Row, Select, Slider, Switch, Text, TextDirection,
    TextField, Tone,
};

/// Most steps a whole-number setting may have to be shown as a slider.
pub const MAX_SLIDER_STEPS: i64 = 200;

/// The control a generic row gets.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    /// Switch.
    Switch(bool),
    /// Choice: options and the selected one.
    Choice(Vec<String>, usize),
    /// Slider: min, max, step, value.
    Slider(f32, f32, f32, f32),
    /// A text field (texts, times, paths, lists as "a, b", numbers with many steps); Enter
    /// stores it.
    Edit(String),
    /// Shown, not editable here (fractional numbers).
    Value(String),
}

/// Longest text typed into a generic row (bytes; settingsd checks the real limits).
pub const MAX_EDIT: usize = 1024;

/// Separator of the entries of a list setting in its text field.
pub const LIST_SEPARATOR: char = ',';

/// Which control an item gets.
pub fn control_of(item: &ItemInfo) -> Control {
    match (&item.kind, &item.value) {
        (ItemKind::Toggle, SettingValue::Flag(on)) => Control::Switch(*on),
        (ItemKind::Choice { choices }, SettingValue::Text(v)) => {
            let ids: Vec<String> = choices.iter().map(|c| c.id.clone()).collect();
            let index = ids.iter().position(|id| id == v).unwrap_or(0);
            Control::Choice(ids, index)
        }
        (ItemKind::Integer { min, max, step }, SettingValue::Integer(v))
            if *step > 0 && (max - min) / step <= MAX_SLIDER_STEPS =>
        {
            Control::Slider(*min as f32, *max as f32, *step as f32, *v as f32)
        }
        (ItemKind::Integer { .. }, SettingValue::Integer(v)) => Control::Edit(v.to_string()),
        (ItemKind::Text { .. }, SettingValue::Text(v)) => Control::Edit(v.clone()),
        (ItemKind::List { .. }, SettingValue::List(l)) => Control::Edit(l.join(", ")),
        (_, v) => Control::Value(value_text(v)),
    }
}

/// A value as text.
pub fn value_text(v: &SettingValue) -> String {
    match v {
        SettingValue::Flag(b) => b.to_string(),
        SettingValue::Integer(i) => i.to_string(),
        SettingValue::Decimal(f) => f.to_string(),
        SettingValue::Text(t) => t.clone(),
        SettingValue::List(l) => l.join(", "),
    }
}

/// A `settingsd` panel as rows.
pub fn generic(cx: &mut Cx<'_>, content: NodeId, id: &str) -> Result<(), UiError> {
    let area = AREAS.get(cx.state.area).map_or("", |a| a.id);
    title(cx, content, k(&format!("app.settings.area.{area}")))?;
    let Some(panel) = cx.state.panel(id).cloned() else {
        let error = cx
            .state
            .panels_error
            .clone()
            .unwrap_or_else(|| ultar_bus::Text::key("app.settings.panel.empty"));
        let bar = InfoBar::new(Tone::Warning, k("app.settings.panel.unavailable"))
            .message(label(&error, cx.tr));
        cx.ui.add(content, bar)?;
        return Ok(());
    };
    super::more::top(cx, content, id)?;
    let card = cx.ui.add(content, Card::new())?;
    let shown: Vec<(usize, &ItemInfo)> = panel
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| !i.template)
        .collect();
    let count = shown.len();
    for (n, (index, item)) in shown.into_iter().enumerate() {
        // A setting nothing follows yet says so instead of offering a switch that only
        // stores a value.
        let wired = crate::wired::takes_effect(id, &item.key);
        let sub = if wired {
            label(&item.description, cx.tr)
        } else {
            k("app.settings.panel.not_yet")
        };
        let mut row = Row::new(label(&item.label, cx.tr)).sublabel(sub);
        if n + 1 == count {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let shown_control = control(cx, row, index, item)?;
        let note = match (wired, item.writable) {
            (false, _) => "app.settings.panel.not_yet",
            (true, false) => "app.settings.panel.read_only",
            (true, true) => continue,
        };
        if let Some(node) = shown_control {
            cx.ui.set_disabled(node, true)?;
            cx.ui.set_tooltip(node, Some(k(note)))?;
        }
    }
    Ok(())
}

/// The choices of a default-app row (`apps.default.*`): the installed apps the launcher
/// reports for the kind, plus the stored value when it is not among them, so the row always
/// shows what is set. Shared with the click handler so both offer the same list.
pub fn default_options(
    more: &crate::state::more::MoreState,
    key: &str,
    current: &str,
) -> Vec<String> {
    let mut options = more
        .candidates
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, apps)| apps.clone())
        .unwrap_or_default();
    if !current.is_empty() && !options.iter().any(|o| o == current) {
        options.push(current.to_owned());
    }
    options
}

/// The setting of the theme pack in use.
pub const THEME_PACK: &str = "appearance.theme_pack";
/// The system's own look.
pub const SYSTEM_PACK: &str = "ultar";

/// The theme packs to choose from as (id, name in `lang`): the system's own look first, then
/// every good pack installed below `dirs`; the one in use stays listed even when its pack is gone.
pub fn pack_options(current: &str, lang: &str, dirs: &[&str]) -> Vec<(String, String)> {
    let mut options = vec![(SYSTEM_PACK.to_owned(), "Ultar".to_owned())];
    for pack in ultar_ui::pack::installed(dirs) {
        if pack.id != SYSTEM_PACK {
            options.push((pack.id.clone(), pack.name(lang).to_owned()));
        }
    }
    if !current.is_empty() && !options.iter().any(|(id, _)| id == current) {
        options.push((current.to_owned(), current.to_owned()));
    }
    options
}

/// What a generic slider writes after its value: `%` for the percentages, nothing for other
/// numbers (the row's description names their unit).
pub fn slider_unit(key: &str) -> &'static str {
    let percent = key.contains("percent")
        || key.ends_with(".font_size")
        || key.ends_with(".brightness")
        || key.ends_with(".volume");
    if percent {
        "%"
    } else {
        ""
    }
}

/// A theme pack is chosen from the installed ones, by its name.
fn pack_select(
    cx: &mut Cx<'_>,
    row: NodeId,
    index: usize,
    item: &ItemInfo,
) -> Result<NodeId, UiError> {
    let current = match &item.value {
        SettingValue::Text(t) => t.as_str(),
        _ => "",
    };
    let options = pack_options(current, cx.tr.lang().code(), &ultar_ui::pack::DIRS);
    let selected = options.iter().position(|(id, _)| id == current);
    let labels = options.iter().map(|(_, name)| Label::data(name)).collect();
    let name = label(&item.label, cx.tr);
    let select = Select::new(name, labels).selected(selected.unwrap_or(0));
    cx.act(row, select, Act::PanelItem(index))
}

/// The control at the end of a generic row (`None`: a value shown as text).
fn control(
    cx: &mut Cx<'_>,
    row: NodeId,
    index: usize,
    item: &ItemInfo,
) -> Result<Option<NodeId>, UiError> {
    let name = label(&item.label, cx.tr);
    let act = Act::PanelItem(index);
    let wide = Sizing::width(super::metrics::brightness_width());
    // A default app is chosen from the installed apps that declare the kind (the launcher's
    // candidates), not typed as free text.
    if item.key.starts_with("apps.default.") {
        let current = match &item.value {
            SettingValue::Text(t) => t.as_str(),
            _ => "",
        };
        let options = default_options(&cx.state.more, &item.key, current);
        let selected = options.iter().position(|o| o == current).unwrap_or(0);
        let labels = options.iter().map(|o| Label::data(o)).collect();
        let select = Select::new(name, labels).selected(selected);
        return Ok(Some(cx.act(row, select, act)?));
    }
    if item.key == THEME_PACK {
        return Ok(Some(pack_select(cx, row, index, item)?));
    }
    let id = match control_of(item) {
        Control::Switch(on) => cx.act(row, Switch::new(name, on), act)?,
        Control::Choice(_, selected) => {
            let ItemKind::Choice { choices } = &item.kind else {
                return Ok(None);
            };
            let options = choices.iter().map(|c| label(&c.label, cx.tr)).collect();
            cx.act(row, Select::new(name, options).selected(selected), act)?
        }
        Control::Slider(min, max, step, value) => {
            // the stored value itself (100% text size, 30 minutes), not the share of the range
            let slider = Slider::new(name, min, max, step)
                .value(value)
                .unit(Label::data(slider_unit(&item.key)));
            cx.act_sized(row, slider, wide, act)?
        }
        Control::Edit(text) => {
            let field = TextField::new(name).text(&text).max_len(MAX_EDIT);
            // Free text may be Arabic; times, paths, hosts, names and numbers read left to
            // right.
            let free = matches!(&item.kind, ItemKind::Text { format } if format == "text");
            let field = if free {
                field
            } else {
                field.direction(TextDirection::Ltr)
            };
            cx.act_sized(row, field, wide, act)?
        }
        Control::Value(text) => {
            cx.ui.add(row, Text::new(Label::data(&text)))?;
            return Ok(None);
        }
    };
    Ok(Some(id))
}

/// An area no service offers settings for in this version.
pub fn no_service(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let area = AREAS.get(cx.state.area).copied().unwrap_or(AREAS[0]);
    title(cx, content, k(&area.label_key()))?;
    let card = cx.ui.add(content, Card::padded())?;
    let empty = EmptyState::new(area.icon, k("app.settings.no_service"))
        .message(k("app.settings.no_service.sub"));
    cx.ui.add(card, empty)?;
    Ok(())
}

/// Displays > Night light: schedule and warmth.
pub fn night_light(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let row = cx.ui.add(content, Flex::row().gap(Space::S8))?;
    let back = IconButton::new(IconId::Back, k("app.settings.night.back"));
    cx.act(row, back, Act::NightBack)?;
    cx.ui.add(
        row,
        Text::new(k("app.settings.display.night")).spec(super::spec::page_title()),
    )?;
    let st = &cx.state.display;
    let card = cx.ui.add(content, Card::new())?;
    let schedules = ["sunset_to_sunrise", "custom", "always"];
    let options = schedules
        .iter()
        .map(|s| k(&format!("settings.display.night_light.schedule.choice.{s}")))
        .collect();
    let index = schedules
        .iter()
        .position(|s| *s == st.night_schedule)
        .unwrap_or(0);
    let r = cx
        .ui
        .add(card, Row::new(k("app.settings.night.schedule")))?;
    let select = Select::new(k("app.settings.night.schedule"), options).selected(index);
    cx.act(r, select, Act::NightSchedule)?;
    let r = cx.ui.add(
        card,
        Row::new(k("app.settings.night.warmth"))
            .sublabel(k("app.settings.night.warmth.sub"))
            .last(),
    )?;
    let warm = Slider::new(k("app.settings.night.warmth"), 1700.0, 6500.0, 100.0)
        .value(st.night_temperature as f32);
    let sizing = Sizing::width(super::metrics::brightness_width());
    cx.act_sized(r, warm, sizing, Act::NightWarmth)?;
    muted(cx.ui, content, k("app.settings.night.note"))?;
    Ok(())
}

#[cfg(test)]
mod pack_tests {
    use super::*;

    #[test]
    fn the_system_look_comes_first_and_a_missing_pack_in_use_stays_listed() {
        let none: [&str; 0] = [];
        assert_eq!(
            pack_options("ultar", "de", &none),
            [("ultar".to_owned(), "Ultar".to_owned())]
        );
        let gone = pack_options("sand", "de", &none);
        assert_eq!(gone.len(), 2);
        assert_eq!(gone[1].0, "sand");
    }
}
