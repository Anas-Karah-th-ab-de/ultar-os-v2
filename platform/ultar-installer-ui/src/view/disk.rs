//! Steps 10 and 11: disk and encryption (board *InstallerDisk*; *InstallerRepair* where Ultar OS
//! is on the disk already).

use super::{k, muted, Cx};
use crate::action::Act;
use crate::engine::{DiskInfo, EngineError, PartRole, Plan};
use crate::wizard::{DiskMode, Encryption, Wizard};
use ultar_bus::messages::volumes_names::disks_called;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, Card, Icon, IconButton, InfoBar, Label, RadioGroup, RadioLayout, Row, Select,
    Slider, Text, TextDirection, TextField, Tone,
};

/// `1.0 TB` / `512 GB` – decimal units as disks are sold (Latin units, §13 no. 65).
pub fn size_text(bytes: u64) -> String {
    const GB: u64 = 1_000_000_000;
    if bytes >= 1000 * GB {
        format!("{:.1} TB", bytes as f64 / (1000 * GB) as f64)
    } else if bytes >= GB {
        format!("{} GB", bytes / GB)
    } else {
        format!("{} MB", bytes / 1_000_000)
    }
}

/// What the disks are called, in their order: the medium's nodes have the kernel's names
/// (`nvme0n1`), which say nothing to a person.
pub fn disk_names(disks: &[DiskInfo], tr: &Translator) -> Vec<String> {
    let names: Vec<&str> = disks.iter().map(|d| d.name.as_str()).collect();
    disks_called(&names, tr)
}

/// A card with a head (title, description, optional end control) set off by a hairline.
fn card(
    cx: &mut Cx<'_>,
    parent: NodeId,
    title: &str,
    sub: Label,
) -> Result<(NodeId, NodeId), UiError> {
    let card = cx.ui.add_sized(parent, Card::new(), Sizing::grow(1))?;
    let head = cx.ui.add(
        card,
        Card::rule(BarEdge::Bottom).flex(
            Flex::row()
                .padding(Padding::all(Space::S16))
                .gap(Space::S16)
                .cross(CrossAlign::Center),
        ),
    )?;
    let texts = cx.ui.add_sized(head, Flex::column(), Sizing::grow(1))?;
    let h2 = TextSpec::title(TypeSize::S17).weight(Weight::Semibold);
    cx.ui.add(texts, Text::new(k(title)).spec(h2))?;
    muted(cx.ui, texts, sub)?;
    Ok((card, head))
}

fn body(cx: &mut Cx<'_>, card: NodeId) -> Result<NodeId, UiError> {
    cx.ui.add(
        card,
        Flex::column()
            .padding(Padding::all(Space::S16))
            .gap(Space::S12),
    )
}

/// Builds the page.
pub fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let row = cx.ui.add(
        content,
        Flex::row().gap(Space::S16).cross(CrossAlign::Start),
    )?;
    disk(cx, row)?;
    match cx.model.wizard.repairs() {
        true => super::repair::side(cx, row),
        false => encryption(cx, row),
    }
}

/// The choice of the disk (its name and size).
fn chooser(cx: &mut Cx<'_>, head: NodeId, w: &Wizard) -> Result<(), UiError> {
    let mut options: Vec<Label> = w
        .disks
        .iter()
        .zip(disk_names(&w.disks, cx.tr))
        .map(|(d, name)| Label::name(&format!("{name} · {}", size_text(d.bytes))))
        .collect();
    if options.is_empty() {
        options.push(k("installer.disk.none"));
    }
    let select = Select::new(k("installer.disk"), options)
        .selected(w.disk.unwrap_or(0))
        .fit();
    let select = cx.act(head, select, Act::DiskSelect)?;
    if w.disks.is_empty() {
        cx.ui.set_disabled(select, true)?;
    }
    Ok(())
}

fn disk(cx: &mut Cx<'_>, row: NodeId) -> Result<(), UiError> {
    let w = cx.model.wizard.clone();
    // (the board says which disk it is about where Ultar OS was found)
    let sub = match w.finds_ultar() {
        true => Label::name(&super::repair::disk_line(&w, cx.tr)),
        false => k("installer.disk.sub"),
    };
    let (card, head) = card(cx, row, "installer.disk", sub)?;
    chooser(cx, head, &w)?;
    let body = body(cx, card)?;
    let group = mode_group(&w);
    cx.act(body, group, Act::DiskMode)?;
    match w.layout.mode {
        DiskMode::Manual => manual(cx, body)?,
        _ if w.finds_ultar() => {}
        _ => {
            let share = Slider::new(k("installer.disk.share"), 0.0, 100.0, 5.0)
                .value(f32::from(w.layout.share))
                .unit(Label::data("%"));
            let share = cx.act(body, share, Act::DiskShare)?;
            if w.layout.mode != DiskMode::Beside {
                cx.ui.set_disabled(share, true)?;
            }
        }
    }
    let refused = match w.repairs() {
        true => w.layout.repair.plan.as_ref().and_then(|p| p.as_ref().err()),
        false => w.plan.as_ref().and_then(|p| p.as_ref().err()),
    };
    if let Some(e) = refused {
        let bar = InfoBar::new(Tone::Danger, k(e.key())).message(error_detail(e));
        cx.ui.add(body, bar)?;
    }
    if w.finds_ultar() {
        return Ok(());
    }
    let note = cx
        .ui
        .add(body, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    cx.ui.add(
        note,
        Icon::new(IconId::Info).small().color(ColorRole::TextMuted),
    )?;
    muted(cx.ui, note, k("installer.disk.note"))?;
    Ok(())
}

/// A way of using the disk: its name, and what it does – the whole disk says what is lost where
/// Ultar OS was `found` on it.
fn mode_keys(mode: DiskMode, found: bool) -> (&'static str, &'static str) {
    match mode {
        DiskMode::Whole if found => ("installer.disk.whole", "installer.disk.whole.found"),
        DiskMode::Whole => ("installer.disk.whole", "installer.disk.whole.sub"),
        DiskMode::Beside => ("installer.disk.beside", "installer.disk.beside.sub"),
        DiskMode::Manual => ("installer.disk.manual", "installer.disk.manual.sub"),
        DiskMode::Repair => ("installer.repair.page.10", "installer.disk.repair.sub"),
    }
}

/// The ways of using the disk; "beside" shows the split, it and "manual" need a GPT. Where Ultar OS
/// is on the disk its repair comes first.
fn mode_group(w: &Wizard) -> RadioGroup {
    let found = w.finds_ultar();
    let keys: Vec<_> = w.modes().iter().map(|m| mode_keys(*m, found)).collect();
    let names = keys.iter().map(|(name, _)| k(name)).collect();
    let mut group = RadioGroup::new(k("installer.disk.mode"), names).layout(RadioLayout::Cards);
    if let Some(i) = w.modes().iter().position(|m| *m == w.layout.mode) {
        group = group.selected(i);
    }
    for (i, (_, does)) in keys.iter().enumerate() {
        group = group.detail(i, k(does));
    }
    if found {
        return group.badge(0, super::repair::found(w));
    }
    let chosen = w.disk.and_then(|i| w.disks.get(i));
    if let Some(d) = chosen {
        if d.table.is_none() {
            let reason = k("installer.reason.no_table");
            group = group.unavailable(1, reason.clone()).unavailable(2, reason);
        } else if let Some(split) = beside_split(w, d) {
            group = group.split(1, split);
        }
    }
    group
}

/// The parts of the disk after installing beside: existing partitions together, then
/// Ultar OS (from the plan), as weights in MiB.
fn beside_split(
    w: &crate::wizard::Wizard,
    d: &crate::engine::DiskInfo,
) -> Option<Vec<(Label, u32)>> {
    let used: u64 = d.table.iter().flatten().map(|e| e.bytes()).sum();
    let ours: u64 = match &w.plan {
        Some(Ok(p)) if p.keep.is_some() => ultar_slots::install::parts(&p.layout)
            .map(|t| t.sectors * 512)
            .sum(),
        _ => 0,
    };
    let mib = |b: u64| u32::try_from((b >> 20).max(1)).unwrap_or(u32::MAX);
    let others = d
        .table
        .iter()
        .flatten()
        .map(|e| e.name.as_str())
        .find(|n| !n.is_empty())
        .unwrap_or("—")
        .to_owned();
    let product = cx_product();
    Some(vec![
        (
            Label::data(&format!("{others} · {}", size_text(used))),
            mib(used),
        ),
        (
            Label::data(&format!("{product} · {}", size_text(ours))),
            mib(ours.max(1 << 20)),
        ),
    ])
}

fn cx_product() -> &'static str {
    ultar_brand::PRODUCT
}

fn error_detail(e: &EngineError) -> Label {
    match e {
        EngineError::NoFreeSpace(need, free) | EngineError::TooSmall(need, free) => {
            Label::key_with(
                "installer.error.sizes",
                &[("need", &size_text(*need)), ("have", &size_text(*free))],
            )
        }
        _ => Label::data(""),
    }
}

/// The manual partition editor: every partition with its role and a delete button, then a
/// new partition (size in MiB, created in the largest free region).
fn manual(cx: &mut Cx<'_>, body: NodeId) -> Result<(), UiError> {
    let w = cx.model.wizard.clone();
    let d = w.disk.and_then(|i| w.disks.get(i)).cloned();
    let list = cx.ui.add(body, Card::new())?;
    let roles: Vec<Label> = PartRole::ALL.iter().map(|r| k(r.key())).collect();
    for (i, p) in w.layout.manual.iter().enumerate() {
        let last = i + 1 == w.layout.manual.len();
        manual_row(cx, list, (i, p, last), d.as_ref(), &roles)?;
    }
    let new = cx
        .ui
        .add(body, Flex::row().gap(Space::S8).cross(CrossAlign::End))?;
    let size = TextField::new(k("installer.manual.size"))
        .labelled()
        .direction(TextDirection::Ltr)
        .max_len(9);
    let size = cx.act_sized(new, size, Sizing::grow(1), Act::ManualSize)?;
    cx.view.manual_size = Some(size);
    cx.act(
        new,
        Button::new(k("installer.manual.create")),
        Act::ManualCreate,
    )?;
    if let Ok(src) = Plan::minimum(&w.machine.source) {
        let mib = |s: u64| (s / ultar_slots::install::MIB).to_string();
        muted(
            cx.ui,
            body,
            Label::key_with(
                "installer.manual.minimum",
                &[
                    ("esp", &mib(src[0])),
                    ("a", &mib(src[1])),
                    ("b", &mib(src[2])),
                    ("data", &mib(src[3])),
                ],
            ),
        )?;
    }
    Ok(())
}

/// One partition of the manual layout: name and size, its use, delete.
fn manual_row(
    cx: &mut Cx<'_>,
    list: NodeId,
    (i, p, last): (usize, &crate::engine::ManualPart, bool),
    d: Option<&crate::engine::DiskInfo>,
    roles: &[Label],
) -> Result<(), UiError> {
    let name = p
        .existing
        .and_then(|e| d?.table.as_ref()?.iter().find(|x| x.index == e))
        .map_or_else(
            || cx.tr.t("installer.manual.new").into_owned(),
            |e| plain_name(&e.name).into_owned(),
        );
    let label = Label::data(&format!("{name} · {}", size_text(p.sectors * 512)));
    let mut row = Row::new(label).sublabel(Label::key_with(
        "installer.manual.at",
        &[("mib", &(p.first / ultar_slots::install::MIB).to_string())],
    ));
    if last {
        row = row.last();
    }
    let row = cx.ui.add(list, row)?;
    let ctl = cx
        .ui
        .add(row, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    let index = PartRole::ALL.iter().position(|r| *r == p.role).unwrap_or(0);
    let mut select = Select::new(
        Label::key_with("installer.manual.role", &[("name", &name)]),
        roles.to_vec(),
    )
    .selected(index)
    .fit();
    if p.existing.is_none() {
        select = select.unavailable(1, k("installer.manual.delete_new"));
    }
    cx.act(ctl, select, Act::ManualRole(i))?;
    let del = IconButton::new(
        IconId::Trash,
        Label::key_with("installer.manual.delete", &[("name", &name)]),
    );
    let del = cx.act(ctl, del, Act::ManualDelete(i))?;
    if p.role == PartRole::Delete {
        cx.ui.set_disabled(del, true)?;
    }
    Ok(())
}

fn encryption(cx: &mut Cx<'_>, row: NodeId) -> Result<(), UiError> {
    let w = cx.model.wizard.clone();
    let (card, _) = card(cx, row, "installer.enc", k("installer.enc.sub"))?;
    let body = body(cx, card)?;
    // VS-1: always encrypted – device chip + PIN where there is a TPM, else the passphrase
    let offered = Encryption::offered(w.machine.tpm);
    let index = offered.iter().position(|m| *m == w.encryption).unwrap_or(0);
    let (labels, details): (Vec<_>, Vec<_>) = offered
        .iter()
        .map(|m| match m {
            Encryption::Tpm => (k("installer.enc.tpm"), k("installer.enc.tpm.sub")),
            _ => (k("installer.enc.pass"), k("installer.enc.pass.sub")),
        })
        .unzip();
    let mut group = RadioGroup::new(k("installer.enc.mode"), labels)
        .selected(index)
        .layout(RadioLayout::Cards);
    for (i, d) in details.into_iter().enumerate() {
        group = group.detail(i, d);
    }
    cx.act(body, group, Act::EncMode)?;
    match w.encryption {
        Encryption::Passphrase => passphrase_fields(cx, body, &w, false)?,
        Encryption::Tpm => passphrase_fields(cx, body, &w, true)?,
        Encryption::None => {}
    }
    if !w.machine.tpm {
        muted(cx.ui, body, k("installer.enc.tpm.reason"))?;
    }
    Ok(())
}

/// The passphrase (or, with `pin`, the device chip's PIN), its repetition and the show button
/// beside the first field.
fn passphrase_fields(
    cx: &mut Cx<'_>,
    body: NodeId,
    w: &crate::wizard::Wizard,
    pin: bool,
) -> Result<(), UiError> {
    let (field, again_key, max) = if pin {
        (
            "installer.enc.pin.field",
            "installer.enc.pin.again",
            ultar_slots::seal::PIN_MAX,
        )
    } else {
        (
            "installer.enc.pass.field",
            "installer.enc.pass.again",
            crate::secret::MAX_SECRET,
        )
    };
    let fields = cx.ui.add(
        body,
        Flex::column().gap(Space::S8).padding(Padding {
            top: Some(Space::S8),
            ..Padding::default()
        }),
    )?;
    let line = cx
        .ui
        .add(fields, Flex::row().gap(Space::S8).cross(CrossAlign::End))?;
    let first = TextField::password(k(field))
        .direction(TextDirection::Auto)
        .labelled()
        .reveal_outside()
        .text(w.secrets.passphrase[0].expose_for_field())
        .max_len(max);
    let a = cx.act_sized(line, first, Sizing::grow(1), Act::EncPass(0))?;
    let show = IconButton::new(IconId::Eye, k("installer.enc.show"));
    cx.act(line, show, Act::EncShow)?;
    let again = TextField::password(k(again_key))
        .direction(TextDirection::Auto)
        .labelled()
        .reveal_outside()
        .text(w.secrets.passphrase[1].expose_for_field())
        .max_len(max);
    let b = cx.act(fields, again, Act::EncPass(1))?;
    cx.view.passes = vec![a, b];
    let [p1, p2] = &w.secrets.passphrase;
    if !p2.is_empty() && p1 != p2 {
        cx.ui.set_error(b, Some(k("installer.enc.differ")))?;
    }
    Ok(())
}
