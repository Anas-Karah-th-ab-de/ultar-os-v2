//! Installer safety: nothing is written before the explicit confirmation on the summary;
//! cancelling at every step writes nothing and ends with "cancelled".
mod common;
use common::*;
use ultar_i18n::Lang;
use ultar_installer_ui::action::Act;
use ultar_installer_ui::wizard::Step;
use ultar_installer_ui::Exit;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn size() -> Size {
    Size::new(1280.0, 800.0)
}

#[test]
fn cancel_at_every_step_writes_nothing() {
    let dir = scratch("cancel");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
    let loopdev = Loop::attach(&tgt);
    let disk = loopdev.as_ref().map_or(tgt.clone(), |l| l.0.clone());
    let before = (sha(&tgt), sha(&src));
    for step in Step::ALL.iter().copied().filter(|s| *s <= Step::Summary) {
        let world = world();
        let mut w = wizard_at(&src, vec![disk_info(&disk, "Disk")], step);
        w.erase_confirmed = step == Step::Summary;
        let mut app = app_with(&world, w, Lang::Ar, ThemeKind::Dark, size());
        let cancel = app
            .view
            .registry
            .node(Act::Cancel)
            .expect("cancel button on every step");
        click(&mut app, cancel);
        assert!(app.model.cancel_dialog, "{step:?}: asks first");
        let yes = app.view.registry.node(Act::CancelYes).expect("dialog");
        click(&mut app, yes);
        assert_eq!(app.exit(), Some(Exit::Cancelled), "{step:?}");
        assert!(app.take_install().is_none(), "{step:?}: nothing to write");
    }
    drop(loopdev);
    assert_eq!(
        (sha(&tgt), sha(&src)),
        before,
        "target and medium unchanged"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cancel_dialog_no_goes_on() {
    let dir = scratch("cancel-no");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
    let world = world();
    let mut app = app_with(
        &world,
        wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Disk),
        Lang::Ar,
        ThemeKind::Dark,
        size(),
    );
    let cancel = app.view.registry.node(Act::Cancel).unwrap();
    click(&mut app, cancel);
    let no = app.view.registry.node(Act::CancelNo).unwrap();
    click(&mut app, no);
    assert!(!app.model.cancel_dialog);
    assert_eq!(app.exit(), None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Which disk is chosen, and which is erased, is said in words: the medium has only the kernel's
/// names of the disks (`nvme0n1`). Two of a kind have a number, so that they are told apart.
#[test]
fn the_chosen_disk_has_a_name_a_person_knows() {
    let dir = scratch("names");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
    let names = ["nvme0n1", "nvme1n1", "usb0"];
    for (chosen, called) in [(1, "Disk 2 · 314 MB"), (2, "USB drive · 314 MB")] {
        for step in [Step::Disk, Step::Summary] {
            let disks = names.map(|name| disk_info(&tgt, name)).to_vec();
            let mut w = wizard_at(&src, disks, step);
            w.choose_disk(chosen);
            let mut app = app_with(&world(), w, Lang::En, ThemeKind::Dark, size());
            let tree = app.ui.a11y_tree();
            let tr = app.ui.translator();
            let said: Vec<_> = tree.iter().map(|n| n.describe(tr)).collect();
            let has = |what: &str| said.iter().any(|t| t.contains(what));
            assert!(has(called), "{step:?}: {called}: {said:#?}");
            assert!(!has("nvme") && !has("usb0"), "{step:?}: {said:#?}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn install_is_only_reachable_through_the_ticked_erase_line() {
    let dir = scratch("confirm");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
    let before = sha(&tgt);
    let world = world();
    let mut app = app_with(
        &world,
        wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Summary),
        Lang::Ar,
        ThemeKind::Dark,
        size(),
    );
    let next = app.view.registry.node(Act::Next).unwrap();
    assert!(app.ui.is_disabled(next), "Install disabled before the tick");
    click(&mut app, next);
    assert!(app.take_install().is_none());
    let confirm = app.view.registry.node(Act::Confirm).unwrap();
    click(&mut app, confirm);
    assert!(app.model.wizard.erase_confirmed);
    assert!(!app.ui.is_disabled(next));
    click(&mut app, confirm);
    assert!(app.ui.is_disabled(next), "untick disables again");
    click(&mut app, confirm);
    let next = app.view.registry.node(Act::Next).unwrap();
    click(&mut app, next);
    let (confirmation, plan) = app.take_install().expect("confirmed install");
    assert_eq!(confirmation.target(), tgt.as_path());
    assert_eq!(plan.target, tgt);
    assert_eq!(app.model.wizard.step, Step::Install);
    assert!(
        app.view.registry.node(Act::Cancel).is_none(),
        "no cancel while writing"
    );
    assert_eq!(sha(&tgt), before, "the app itself never writes");
    app.finished(Ok(())).unwrap();
    assert_eq!(app.model.wizard.step, Step::Done);
    let restart = app.view.registry.node(Act::Restart).unwrap();
    click(&mut app, restart);
    assert_eq!(app.exit(), Some(Exit::Restart));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn choosing_another_disk_clears_the_tick() {
    let dir = scratch("redisk");
    let src = medium(&dir);
    let a = target(&dir, 300 * MIB);
    let b = dir.join("b.img");
    gpt_image(&b, 300 * MIB, &[]);
    let mut w = wizard_at(
        &src,
        vec![disk_info(&a, "A"), disk_info(&b, "B")],
        Step::Summary,
    );
    w.erase_confirmed = true;
    w.choose_disk(1);
    assert!(!w.erase_confirmed, "a new disk needs a new confirmation");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_failure_is_said_in_every_language_with_a_way_out() {
    use std::io::ErrorKind::Other;
    use ultar_installer_ui::engine::EngineError as E;
    let dir = scratch("fehler");
    let src = medium(&dir);
    let tgt = target(&dir, 300 * MIB);
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = ultar_installer_ui::i18n::translator(lang);
        let mut said = std::collections::BTreeSet::new();
        for e in [
            E::Io("write", Other),
            E::Medium(Other),
            E::TooSmall(2, 1),
            E::TargetChanged,
            E::Verify("ULTAR-EFI"),
            E::Gpt,
            E::NoSource("GPT"),
            E::Older(1, 2),
        ] {
            assert!(tr.has(e.key()), "{lang:?} {}", e.key());
            said.insert(tr.t(e.key()).into_owned());
            let world = world();
            let w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Install);
            let mut app = app_with(&world, w, lang, ThemeKind::Dark, size());
            app.finished(Err(e)).unwrap();
            assert!(app.model.failure.is_some());
            let restart = app.view.registry.node(Act::Restart).unwrap();
            click(&mut app, restart);
            assert_eq!(app.exit(), Some(Exit::Restart));
        }
        assert_eq!(said.len(), 8, "{lang:?}: each failure has its own words");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
