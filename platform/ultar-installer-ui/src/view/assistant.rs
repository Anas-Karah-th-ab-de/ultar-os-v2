//! Step 8 › Assistant (boards InstallerModelTier, InstallerModelSource; OFFEN-PLAN 5.14c): the
//! size of the language model with how each fits this device, voice control "Hey KM", and where
//! the model comes from. Pack names and sizes are data; nothing is loaded here.

use super::{body_muted, k, muted, Cx};
use crate::action::Act;
use crate::assistant::{AssistantPage, Fit, ModelSource, OfferedPack};
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, InfoBar, Label, RadioGroup, RadioLayout, Row, Switch, Text, Tone};

/// Width of the column beside the sizes (board: 90 grid units of 4).
const SIDE_WIDTH: f32 = 360.0;

/// Bytes in gigabytes with one decimal (data).
pub fn gigabytes(bytes: u64) -> String {
    let tenths = bytes / 100_000_000;
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// The words for how a pack fits.
pub fn fit_key(fit: Fit) -> &'static str {
    match fit {
        Fit::Fits { best: true } => "installer.model.fit.best",
        Fit::Fits { best: false } => "installer.model.fit.fits",
        Fit::Memory(_) => "installer.model.fit.memory",
        Fit::Graphics => "installer.model.fit.graphics",
        Fit::Space(_) => "installer.model.fit.space",
        Fit::Addition => "installer.model.fit.addition",
    }
}

fn header(cx: &mut Cx<'_>, content: NodeId, page: &str) -> Result<(), UiError> {
    let col = cx.ui.add(content, Flex::column())?;
    let title = TextSpec::title(TypeSize::S20);
    let key = format!("installer.model.{page}.title");
    cx.ui.add(col, Text::new(k(&key)).spec(title))?;
    body_muted(cx.ui, col, k(&format!("installer.model.{page}.sub")))?;
    Ok(())
}

fn tier_label(p: &OfferedPack) -> Label {
    let size = gigabytes(p.size);
    let key = format!("installer.model.tier.{}", p.tier);
    Label::key_with(key, &[("size", &size)])
}

fn tiers(cx: &mut Cx<'_>, parent: NodeId) -> Result<(), UiError> {
    let model = cx.model;
    let a = &model.wizard.prefs.assistant;
    let labels = a.packs.iter().map(tier_label).collect();
    let mut group = RadioGroup::new(k("installer.model.tiers"), labels).layout(RadioLayout::Cards);
    let chosen = a.choice().map(|p| p.id.clone());
    for (i, p) in a.packs.iter().enumerate() {
        group = if p.fits() {
            group.detail(i, k(fit_key(p.fit)))
        } else {
            group.unavailable(i, k(fit_key(p.fit)))
        };
        if chosen.as_deref() == Some(p.id.as_str()) {
            group = group.selected(i);
        }
    }
    cx.act(parent, group, Act::ModelTier).map(|_| ())
}

fn side(cx: &mut Cx<'_>, parent: NodeId) -> Result<(), UiError> {
    let model = cx.model;
    let a = &model.wizard.prefs.assistant;
    let ram = gigabytes(a.ram_mb.saturating_mul(1_048_576));
    let gpu = if a.vulkan {
        "installer.model.device.gpu"
    } else {
        "installer.model.device.nogpu"
    };
    let voice = a.voice;
    let col = Flex::column().gap(Space::S12);
    let col = cx.ui.add_sized(parent, col, Sizing::width(SIDE_WIDTH))?;
    let device = cx.ui.add(col, Card::new())?;
    let facts = Label::key_with(gpu, &[("ram", &ram)]);
    let row = Row::new(k("installer.model.device")).sublabel(facts).last();
    cx.ui.add(device, row)?;
    let card = cx.ui.add(col, Card::new())?;
    let row = Row::new(k("installer.model.voice"))
        .sublabel(k("installer.model.voice.sub"))
        .last();
    let row = cx.ui.add(card, row)?;
    cx.act(
        row,
        Switch::new(k("installer.model.voice"), voice),
        Act::ModelVoice,
    )?;
    muted(cx.ui, col, k("installer.model.tier.note"))?;
    Ok(())
}

fn tier_page(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    header(cx, content, "tier")?;
    let line = Flex::row().gap(Space::S16).cross(CrossAlign::Start);
    let line = cx.ui.add(content, line)?;
    let sizes = cx.ui.add_sized(line, Flex::column(), Sizing::grow(1))?;
    tiers(cx, sizes)?;
    side(cx, line)
}

fn source_key(s: ModelSource) -> &'static str {
    match s {
        ModelSource::Stick => "stick",
        ModelSource::Server => "server",
        ModelSource::Later => "later",
    }
}

fn source_page(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    header(cx, content, "source")?;
    let model = cx.model;
    let a = &model.wizard.prefs.assistant;
    let sources = a.sources();
    let tr = cx.tr;
    let pack = a.choice().map(|p| {
        let key = format!("installer.model.tier.{}", p.tier);
        let tier = tr.t(&key);
        // the tier word without its size placeholder, then the size
        let word = tier.split(" · ").next().unwrap_or("").to_owned();
        format!("{word} {}", gigabytes(p.size))
    });
    let labels = sources
        .iter()
        .map(|s| k(&format!("installer.model.source.{}", source_key(*s))))
        .collect();
    let mut group = RadioGroup::new(k("installer.model.source"), labels).layout(RadioLayout::Cards);
    for (i, s) in sources.iter().enumerate() {
        let key = format!("installer.model.source.{}.sub", source_key(*s));
        let detail = match (s, &pack) {
            (ModelSource::Stick, Some(p)) => Label::key_with(key, &[("pack", p)]),
            _ => k(&key),
        };
        group = group.detail(i, detail);
        if *s == a.source {
            group = group.selected(i);
        }
    }
    cx.act(content, group, Act::ModelSource)?;
    let bar = InfoBar::new(Tone::Info, k("installer.model.source.private"))
        .message(k("installer.model.source.private.sub"));
    cx.ui.add(content, bar)?;
    Ok(())
}

/// Builds the page of step 8 › Assistant that is shown.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId, page: AssistantPage) -> Result<(), UiError> {
    match page {
        AssistantPage::Tier => tier_page(cx, content),
        AssistantPage::Source => source_page(cx, content),
    }
}
