//! The section "Set up the helper" on Settings › Assistant (ADR adr-modellpakete, OFFEN-PLAN
//! 5.14b): what the device offers (memory, graphics unit, free space), the signed model packs
//! on the drives with how each fits, one button to install the one that fits, and the
//! progress (question, copy and check, assemble). Pack names, sizes and licences are data.

use super::{k, section, Cx};
use crate::action::Act;
use crate::update::models::shown;
use ultar_bus::messages::model::{Failure, Fit, ModelState, Pack, Phase};
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, EmptyState, Label, Progress, Row, Tone};

/// Bytes in gigabytes with one decimal (data).
pub fn gigabytes(bytes: u64) -> String {
    let tenths = bytes / 100_000_000;
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// The words for how a pack fits.
pub fn fit_key(fit: Fit) -> &'static str {
    match fit {
        Fit::Best => "app.settings.models.fit.best",
        Fit::Fits => "app.settings.models.fit.fits",
        Fit::Memory => "app.settings.models.fit.memory",
        Fit::Graphics => "app.settings.models.fit.graphics",
        Fit::Space => "app.settings.models.fit.space",
        Fit::Addition => "app.settings.models.fit.addition",
    }
}

/// The words for what the service does (`None`: nothing to show).
pub fn phase_key(state: &ModelState) -> Option<&'static str> {
    Some(match state.phase {
        Phase::Idle => return None,
        Phase::Confirming => "app.settings.models.phase.confirming",
        Phase::Copying => "app.settings.models.phase.copying",
        Phase::Assembling => "app.settings.models.phase.assembling",
        Phase::Done => "app.settings.models.phase.done",
        Phase::Failed => match state.failure {
            Failure::Declined => "app.settings.models.failure.declined",
            Failure::Checksum => "app.settings.models.failure.checksum",
            Failure::Missing => "app.settings.models.failure.missing",
            Failure::Space => "app.settings.models.failure.space",
            Failure::Io | Failure::None => "app.settings.models.failure.io",
        },
    })
}

fn device(cx: &mut Cx<'_>, card: NodeId, state: &ModelState) -> Result<(), UiError> {
    let ram = Row::new(k("app.settings.models.ram")).sublabel(Label::data(&gigabytes(
        state.ram_mb.saturating_mul(1_048_576),
    )));
    cx.ui.add(card, ram)?;
    let gpu = if state.vulkan {
        "app.settings.models.gpu.yes"
    } else {
        "app.settings.models.gpu.no"
    };
    cx.ui.add(
        card,
        Row::new(k("app.settings.models.gpu")).sublabel(k(gpu)),
    )?;
    let free =
        Row::new(k("app.settings.models.free")).sublabel(Label::data(&gigabytes(state.free)));
    cx.ui.add(card, free)?;
    Ok(())
}

fn job(cx: &mut Cx<'_>, card: NodeId, state: &ModelState) -> Result<(), UiError> {
    let Some(key) = phase_key(state) else {
        return Ok(());
    };
    let tone = match state.phase {
        Phase::Failed => Tone::Danger,
        Phase::Done => Tone::Success,
        _ => Tone::Neutral,
    };
    let of = state.packs.iter().find(|p| p.id == state.job);
    let of = of.map_or(state.job.as_str(), |p| p.name_in(cx.tr.lang().code()));
    let row = Row::new(k(key)).sublabel(Label::name(of));
    let row = cx.ui.add(card, row)?;
    cx.ui.add(row, Badge::new(k(key)).tone(tone))?;
    if matches!(state.phase, Phase::Copying | Phase::Assembling) && state.total > 0 {
        let share = state.done as f32 / state.total as f32;
        let bar = Progress::new(k("app.settings.models.phase.copying")).value(share);
        cx.ui.add(card, bar)?;
    }
    Ok(())
}

/// Size, size class and licence of a pack, as far as they are known, one after the other in the
/// direction of the interface.
fn about(p: &Pack, tr: &Translator) -> Label {
    let tier = format!("app.settings.models.tier.{}", p.tier);
    let tier = Some(tr.t(&tier)).filter(|said| *said != tier);
    let size = Some(gigabytes(p.size)).filter(|_| p.size > 0);
    let licence = Some(p.licence.clone()).filter(|l| !l.is_empty());
    let known = [size, tier.map(|t| t.into_owned()), licence];
    Label::line(&known.into_iter().flatten().collect::<Vec<_>>())
}

fn pack(cx: &mut Cx<'_>, card: NodeId, i: usize, p: &Pack, idle: bool) -> Result<(), UiError> {
    let name = Label::name(p.name_in(cx.tr.lang().code()));
    let row = Row::new(name).sublabel(about(p, cx.tr));
    let row = cx.ui.add(card, row)?;
    if p.installed {
        // a row holds one control: the mark and "Remove" sit in one line
        let line = ultar_ui::layout::Flex::row()
            .gap(ultar_ui::tokens::Space::S8)
            .cross(ultar_ui::layout::CrossAlign::Center);
        let row = cx.ui.add(row, line)?;
        let mark = Badge::new(k("app.settings.models.installed")).tone(Tone::Success);
        cx.ui.add(row, mark.with(IconId::Check))?;
        if idle {
            // board HelperModelSheet: the installed model offers "Remove" (model.remove)
            let remove = Button::new(k("app.settings.models.remove"))
                .variant(ButtonVariant::Danger)
                .icon(IconId::Trash);
            cx.act(row, remove, Act::ModelRemove(i))?;
        }
    } else if matches!(p.fit, Fit::Best | Fit::Fits) && idle {
        let mut install = Button::new(k("app.settings.models.install"));
        if p.fit == Fit::Best {
            install = install.variant(ButtonVariant::Primary);
        }
        cx.act(row, install, Act::ModelInstall(i))?;
    } else {
        let tone = if matches!(p.fit, Fit::Best | Fit::Fits) {
            Tone::Neutral
        } else {
            Tone::Warning
        };
        cx.ui.add(row, Badge::new(k(fit_key(p.fit))).tone(tone))?;
    }
    Ok(())
}

/// Adds the section; nothing on a device without the model-pack service.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(state) = cx.state.status.models.clone() else {
        return Ok(());
    };
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.models.title"),
        Some(k("app.settings.models.sub")),
    )?;
    device(cx, card, &state)?;
    job(cx, card, &state)?;
    let packs = shown(cx.state);
    if packs.is_empty() {
        let empty = EmptyState::new(IconId::Spark, k("app.settings.models.none"))
            .message(k("app.settings.models.none.sub"));
        cx.ui.add(card, empty)?;
    }
    let idle = matches!(state.phase, Phase::Idle | Phase::Done | Phase::Failed);
    for (i, p) in packs.iter().enumerate() {
        pack(cx, card, i, p, idle)?;
    }
    if state.refused > 0 {
        let row = Row::new(k("app.settings.models.refused"))
            .sublabel(Label::data(&state.refused.to_string()));
        cx.ui.add(card, row)?;
    }
    let scan = Row::new(k("app.settings.models.scan.row")).last();
    let row = cx.ui.add(card, scan)?;
    cx.act(
        row,
        Button::new(k("app.settings.models.scan")),
        Act::ModelScan,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_words() {
        assert_eq!(gigabytes(36_239_741_332), "36.2 GB");
        let failed = ModelState {
            phase: Phase::Failed,
            failure: Failure::Declined,
            ..ModelState::default()
        };
        assert_eq!(
            phase_key(&failed),
            Some("app.settings.models.failure.declined")
        );
        assert_eq!(phase_key(&ModelState::default()), None);
        assert_eq!(fit_key(Fit::Best), "app.settings.models.fit.best");
    }

    #[test]
    fn a_pack_is_described_by_what_is_known_of_it() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::De, None);
        let line = |parts: &[&str]| {
            let parts: Vec<String> = parts.iter().map(|p| (*p).to_owned()).collect();
            Label::line(&parts)
        };
        let mut p = Pack {
            size: 1_300_000_000,
            tier: "klein".into(),
            licence: "Apache-2.0".into(),
            ..Pack::default()
        };
        assert_eq!(about(&p, &tr), line(&["1.3 GB", "Klein", "Apache-2.0"]));
        // (as one value the Latin letters at the front turned the Arabic line around)
        let arabic = crate::i18n::translator(ultar_i18n::Lang::Ar, None);
        let small = arabic.t("app.settings.models.tier.klein").into_owned();
        assert_eq!(about(&p, &arabic), line(&["1.3 GB", &small, "Apache-2.0"]));
        // installed by a version that kept no more than its files
        (p.tier, p.licence) = (String::new(), String::new());
        assert_eq!(about(&p, &tr), line(&["1.3 GB"]));
    }
}
