//! Reference pictures of the helper's sheet (UI plan §3.4, R3): its states – off, empty,
//! running with five steps (done, not confirmed, failed, not allowed, waiting for you)
//! while thinking on a paired device, and answered with earlier requests – Arabic and
//! English, dark and light – with the helper's figure in its corner while the helper runs
//! (HL-1). `ULTAR_UPDATE_SNAPSHOTS=1` writes the references.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::agent::{Answer, Area, Brain, Progress, Step, StepOutcome};
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::{figure, Open};
use ultar_desktop::shell::Outcome;
use ultar_ui::geom::Size;

fn step(tool: &str, area: Area, detail: &str, outcome: StepOutcome) -> Progress {
    let mut step = Step::new(tool, outcome, area);
    step.detail = detail.to_owned();
    Progress::Step(step)
}

/// The screen with the bar and the sheet as the compositor composes them.
fn screen(h: &mut Harness) -> ultar_ui::snapshot::Image {
    h.shell.d.open = Open::Helper;
    composed(h)
}

/// The screen as it is, the helper's figure included.
fn composed(h: &mut Harness) -> ultar_ui::snapshot::Image {
    h.apply(Outcome::surfaces());
    let bar_size = Size::new(SCREEN.w, 56.0);
    let mut screen = blank_of(h.look.theme, SCREEN);
    let top = (SCREEN.h - 56.0) as i32;
    over(&mut screen, &mut h.bar, bar_size, (0, top));
    if let Some(p) = &mut h.popup {
        let size = p.size;
        let at = (p.offset.0, top + p.offset.1);
        over(&mut screen, &mut p.view, size, at);
    }
    // the helper's figure above every window, in its corner (HL-1)
    let rtl = h.look.lang.direction().is_rtl();
    let panels = figure::Panels {
        top: 0.0,
        bottom: 56.0,
    };
    let at = figure::place(None, SCREEN, panels, rtl);
    if let Some((mut view, place)) =
        ultar_desktop::view::figure::build(&h.shell.d, at, h.look, SCREEN, &h.shell.tr).unwrap()
    {
        let at = (place.offset.0, top + place.offset.1);
        over(&mut screen, &mut view, place.surface, at);
    }
    screen
}

fn running(h: &mut Harness) {
    let helper = &mut h.shell.d.overview.helper;
    helper.brain = Some(Brain::Mesh("dev-1".into()));
    helper.lender = "Office PC".into();
    helper.acts = Some(true);
    helper.ask("Tidy up and tell Sami I am late");
    for p in [
        step("list_apps", Area::Apps, "", StepOutcome::Done),
        step(
            "close_app",
            Area::Apps,
            "org.ultar.office",
            StepOutcome::NotConfirmed,
        ),
        step("eject", Area::Storage, "usb-1", StepOutcome::Failed),
        step("power_off", Area::Power, "", StepOutcome::NotAllowed),
        step("open_app", Area::Apps, "org.ultar.phone", StepOutcome::Done),
        Progress::Waiting("send_text".into()),
    ] {
        helper.progress(p);
    }
}

fn answered(h: &mut Harness) {
    let helper = &mut h.shell.d.overview.helper;
    helper.brain = Some(Brain::Local);
    for asked in ["Make it dark", "How full is the disk?", "Mute the sound"] {
        helper.ask(asked);
        helper.progress(step("set_volume", Area::Sound, "0", StepOutcome::Done));
        let answer = Answer {
            text: Text::key("agent.says").with(TextArg::Verbatim("OK.".into())),
            brain: Brain::Local,
            steps: helper.turns.last().unwrap().steps.clone(),
        };
        helper.answer(asked, answer);
    }
}

#[test]
fn the_helper_sheet_looks_as_designed_in_each_state() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut off = Harness::new(lang, theme);
        let img = screen(&mut off);
        check("helper-off", lang, theme, &img, &mut problems);

        let mut empty = Harness::new(lang, theme);
        empty.shell.d.overview.sources.helper = true;
        empty.shell.d.overview.helper.brain = Some(Brain::Local);
        let img = screen(&mut empty);
        check("helper-empty", lang, theme, &img, &mut problems);

        let mut busy = Harness::new(lang, theme);
        busy.shell.d.overview.sources.helper = true;
        running(&mut busy);
        let img = screen(&mut busy);
        check("helper-steps", lang, theme, &img, &mut problems);

        let mut done = Harness::new(lang, theme);
        done.shell.d.overview.sources.helper = true;
        answered(&mut done);
        let img = screen(&mut done);
        check("helper-answered", lang, theme, &img, &mut problems);

        // the sheet closed: the figure in its corner, resting and at work
        let mut rest = Harness::new(lang, theme);
        rest.shell.d.overview.sources.helper = true;
        // the figure only shows with a model (DEMO-1)
        rest.shell.d.overview.helper.brain = Some(Brain::Local);
        let img = composed(&mut rest);
        check("helper-figure", lang, theme, &img, &mut problems);
        let mut work = Harness::new(lang, theme);
        work.shell.d.overview.sources.helper = true;
        work.shell.d.overview.helper.ask("What is on the screen?");
        let img = composed(&mut work);
        check("helper-figure-working", lang, theme, &img, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
