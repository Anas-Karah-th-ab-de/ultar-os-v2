//! Pages without a board of their own: a `settingsd` panel as rows (switches, choices, sliders
//! and text fields), an area no service offers, and Displays > Night light.

use super::{k, muted, title, Cx};
use crate::action::Act;
use crate::areas::AREAS;
use crate::i18n::label;
use ultar_bus::messages::docsign::PROVIDER_SETTING;
use ultar_bus::messages::settings::{ItemInfo, ItemKind, SettingValue};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::text::plain_name;
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, EmptyState, IconButton, InfoBar, Label, Row, Select,
    Slider, Switch, Text, TextDirection, TextField, Tone,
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
    /// A file or folder, chosen in Files – never typed (formats `path` and `file`).
    Place(String),
    /// Folders, each chosen in Files (a list of format `path`).
    Places(Vec<String>),
}

/// Whether a text format names a place: the person chooses it in Files instead of typing
/// a path (`docs/archiv/integration/file-picker.md`).
pub fn is_place_format(format: &str) -> bool {
    matches!(format, "path" | "file")
}

/// Where the person's areas and the mounted drives are on the device.
const AREAS_ROOT: &str = "/data/ultar/areas/";
const DRIVES_ROOT: &str = "/run/ultar/media/";

/// A stored place as the person reads it: the name of the area or drive and the folders
/// below it ("Documents › Contracts"), not a path, with everything in their names to be seen. A
/// value from elsewhere is shown as it is.
pub fn place_text(path: &str, tr: &ultar_i18n::Translator) -> String {
    let parts = |rest: &str| -> Vec<String> {
        rest.split('/')
            .filter(|p| !p.is_empty())
            .map(|p| plain_name(p).into_owned())
            .collect()
    };
    let named = if let Some(rest) = path.strip_prefix(AREAS_ROOT) {
        let mut names = parts(rest);
        if let Some(area) = names.first_mut() {
            let key = format!("app.settings.place.{area}");
            if tr.has(&key) {
                *area = tr.t(&key).into_owned();
            }
        }
        names
    } else if let Some(rest) = path.strip_prefix(DRIVES_ROOT) {
        // below the drives' root comes the person, then the drive
        parts(rest).into_iter().skip(1).collect()
    } else {
        Vec::new()
    };
    if named.is_empty() {
        path.to_owned()
    } else {
        named.join(" › ")
    }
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
        (ItemKind::Text { format }, SettingValue::Text(v)) if is_place_format(format) => {
            Control::Place(v.clone())
        }
        (ItemKind::List { format, .. }, SettingValue::List(l)) if is_place_format(format) => {
            Control::Places(l.clone())
        }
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
    super::summary_line(cx, content, area)?;
    if cx.state.panel(id).is_none() {
        let error = cx
            .state
            .panels_error
            .clone()
            .unwrap_or_else(|| ultar_bus::Text::key("app.settings.panel.empty"));
        let bar = InfoBar::new(Tone::Warning, k("app.settings.panel.unavailable"))
            .message(label(&error, cx.tr));
        cx.ui.add(content, bar)?;
        return Ok(());
    }
    super::more::top(cx, content, id)?;
    let shown: Vec<(usize, ItemInfo)> = cx
        .state
        .shown_rows(id)
        .into_iter()
        .map(|(i, item)| (i, item.clone()))
        .collect();
    if shown.is_empty() {
        if !super::more::has_top(id) {
            nothing_yet(cx, content)?;
        }
        return Ok(());
    }
    let card = cx.ui.add(content, Card::new())?;
    rows(cx, card, id, &shown)
}

/// The rows of `keys` of panel `id` on a page of their own (those its page would show), in the
/// order of `keys`.
pub(crate) fn rows_of(
    cx: &mut Cx<'_>,
    card: NodeId,
    id: &str,
    keys: &[&str],
) -> Result<(), UiError> {
    let listed = cx.state.shown_rows(id);
    let shown: Vec<(usize, ItemInfo)> = keys
        .iter()
        .filter_map(|key| listed.iter().find(|(_, item)| item.key == *key))
        .map(|(i, item)| (*i, (*item).clone()))
        .collect();
    rows(cx, card, id, &shown)
}

fn rows(
    cx: &mut Cx<'_>,
    card: NodeId,
    id: &str,
    shown: &[(usize, ItemInfo)],
) -> Result<(), UiError> {
    let count = shown.len();
    for (n, (index, item)) in shown.iter().enumerate() {
        // Without the developer option only rows that take effect are listed; with it, a
        // setting nothing follows yet says so instead of offering a switch that only stores
        // a value.
        let wired = crate::wired::takes_effect(id, &item.key);
        let sub = if wired {
            describe(cx, item)
        } else {
            k("app.settings.panel.not_yet")
        };
        let mut row = Row::new(label(&item.label, cx.tr)).sublabel(sub);
        if n + 1 == count {
            row = row.last();
        }
        let parent = highlight(cx, card, &item.key)?;
        let row = cx.ui.add(parent, row)?;
        let shown_control = control(cx, row, *index, item, wired && item.writable)?;
        warn_of(cx, parent, *index, item)?;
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

/// What a row says of its setting. The time window for updates goes by the clock of the device:
/// its two rows name the time zone too.
fn describe(cx: &Cx<'_>, item: &ItemInfo) -> Label {
    let text = label(&item.description, cx.tr);
    let zone = (item.key.starts_with("updates.window."))
        .then(|| cx.state.time_zone())
        .flatten();
    let Some(zone) = zone else {
        return text;
    };
    let text = text.resolve(cx.tr).into_owned();
    let args = [("text", text.as_str()), ("zone", zone)];
    Label::key_with("app.settings.panel.zone", &args)
}

/// What has to be said of a value that is taken as it is: a provider of time stamps without TLS.
/// Whoever sits on the way can answer in its place, and the signing service keeps the authority
/// behind the first answer (`ultar-docsign`, `tsp::judge`). Many providers have no other address,
/// so it is not refused. The view keeps it: the app scrolls to it.
fn warn_of(cx: &mut Cx<'_>, parent: NodeId, index: usize, item: &ItemInfo) -> Result<(), UiError> {
    let SettingValue::Text(address) = &item.value else {
        return Ok(());
    };
    let plain = address.trim().to_ascii_lowercase().starts_with("http://");
    if item.key == PROVIDER_SETTING && plain {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.time_stamp.plain"));
        let bar = bar.message(k("app.settings.time_stamp.plain.sub"));
        let bar = cx.ui.add(parent, bar)?;
        cx.view.warning = Some((Act::PanelItem(index), bar));
    }
    Ok(())
}

/// The parent of a row: the card, or for the row the search led to a highlighted region in
/// it (remembered in the view: the app scrolls to it).
fn highlight(cx: &mut Cx<'_>, card: NodeId, key: &str) -> Result<NodeId, UiError> {
    let found = cx.state.highlight.as_ref().is_some_and(|h| h.key == key);
    if !found {
        return Ok(card);
    }
    let region = Card::region(ColorRole::Hover, BarEdge::Start);
    let node = cx.ui.add(card, region)?;
    cx.view.highlight = Some(node);
    Ok(node)
}

/// A panel none of whose rows takes effect yet: an empty state that says so and where the
/// planned settings can be seen – instead of greyed rows without effect (R2).
fn nothing_yet(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let area = AREAS.get(cx.state.area).copied().unwrap_or(AREAS[0]);
    let card = cx.ui.add(content, Card::padded())?;
    let empty = EmptyState::new(area.icon, k("app.settings.panel.planned_only"))
        .message(k("app.settings.panel.planned_only.sub"));
    cx.ui.add(card, empty)?;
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
pub const THEME_PACK: &str = ultar_look::keys::THEME_PACK;
/// The system's own look.
pub const SYSTEM_PACK: &str = ultar_look::SYSTEM_PACK;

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

/// A default app is chosen from the installed apps that declare the kind (the launcher's
/// candidates), not typed as free text.
fn default_app_select(
    cx: &mut Cx<'_>,
    row: NodeId,
    index: usize,
    item: &ItemInfo,
) -> Result<NodeId, UiError> {
    let current = match &item.value {
        SettingValue::Text(t) => t.as_str(),
        _ => "",
    };
    let options = default_options(&cx.state.more, &item.key, current);
    let selected = options.iter().position(|o| o == current).unwrap_or(0);
    let labels = options.iter().map(|o| super::names::app(cx.tr, o));
    let select = Select::new(label(&item.label, cx.tr), labels.collect()).selected(selected);
    cx.act(row, select, Act::PanelItem(index))
}

/// The control at the end of a generic row (`None`: a value shown as text).
fn control(
    cx: &mut Cx<'_>,
    row: NodeId,
    index: usize,
    item: &ItemInfo,
    usable: bool,
) -> Result<Option<NodeId>, UiError> {
    let name = label(&item.label, cx.tr);
    let act = Act::PanelItem(index);
    let wide = Sizing::width(super::metrics::brightness_width());
    if item.key.starts_with("apps.default.") {
        return Ok(Some(default_app_select(cx, row, index, item)?));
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
            let text = in_effect(cx.state, &item.key, text);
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
        Control::Place(path) => place(cx, row, index, &[path], usable, "choose")?,
        Control::Places(paths) => place(cx, row, index, &paths, usable, "add")?,
    };
    Ok(Some(id))
}

/// The input languages of the Keyboard page.
pub const INPUT_LANGUAGES: &str = "keyboard.input_languages";

/// What an editable row shows: its value, or for an empty list of input languages the ones
/// in effect – the region's layouts (`ar_en` → "ar, en"), as the shell uses them (UI-UMBAU N8:
/// the field stood empty while Arabic and English were active).
pub fn in_effect(state: &crate::state::State, key: &str, text: String) -> String {
    if key != INPUT_LANGUAGES || !text.trim().is_empty() {
        return text;
    }
    let layouts = state
        .panels
        .iter()
        .flat_map(|p| p.items.iter())
        .find(|i| i.key == "region.keyboard.layouts")
        .map(|i| &i.value);
    match layouts {
        Some(SettingValue::Text(t)) if !t.is_empty() => {
            let sep = format!("{LIST_SEPARATOR} ");
            t.split('_').collect::<Vec<_>>().join(&sep)
        }
        _ => text,
    }
}

/// The end of a place row: what is chosen, "Remove" (only with something chosen) and the
/// button that opens Files as the picker – its node is the row's control.
fn place(
    cx: &mut Cx<'_>,
    row: NodeId,
    index: usize,
    paths: &[String],
    usable: bool,
    verb: &str,
) -> Result<NodeId, UiError> {
    let names: Vec<String> = paths
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| place_text(p, cx.tr))
        .collect();
    let chosen = !names.is_empty();
    let shown = match chosen {
        true => Label::data(&names.join(" · ")),
        false => k("app.settings.place.none"),
    };
    // a row holds one control: the three parts share a line
    let line = Flex::row()
        .gap(Space::S8)
        .cross(ultar_ui::layout::CrossAlign::Center);
    let row = cx.ui.add(row, line)?;
    cx.ui.add(
        row,
        Text::new(shown).color(ultar_ui::tokens::ColorRole::TextMuted),
    )?;
    if chosen {
        let clear = Button::new(k("app.settings.place.clear")).variant(ButtonVariant::Quiet);
        let clear = cx.act(row, clear, Act::PanelItemClear(index))?;
        cx.ui.set_disabled(clear, !usable)?;
    }
    let pick = Button::new(k(&format!("app.settings.place.{verb}")));
    cx.act(row, pick, Act::PanelItem(index))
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
