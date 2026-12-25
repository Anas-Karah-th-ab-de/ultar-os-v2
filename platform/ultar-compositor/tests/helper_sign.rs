//! The helper's signs over everything (board HelperGlow, OFFEN-PLAN 5.4): the edges of the
//! screen glow over a fullscreen window too, only there and only while they should – never on a
//! locked screen, never around a system dialog; the helper's figure stays when the bar it is
//! attached to is hidden, the bar's other popups go. Only the shell sets them.

mod common;

use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Edge, ErrorCode, Event, Glow, HelperSign, OutputId, Request, Rights, Role, SurfaceId,
    WindowState,
};
use ultar_ui::tokens::ColorRole;

const SHELL_UID: u32 = 5001;
const SYSTEM_UID: u32 = 5002;
const APP_UID: u32 = 5003;
const GREY: u32 = 0x40_4040;
const BAR: SurfaceId = SurfaceId(1);

fn setup() -> (Compositor, Peer) {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    let system = Rights::LOCK_SCREEN.union(Rights::SYSTEM_DIALOG);
    rights.grant(SYSTEM_UID, system);
    let config = Config {
        rights,
        ..test_config()
    };
    let mut comp = compositor(config, &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let role = Role::Panel {
        edge: Edge::Bottom,
        size: 56,
    };
    shell.send(&Request::CreateSurface { surface: BAR, role });
    shell.pump(&mut comp);
    shell.draw(&mut comp, BAR, GREY);
    (comp, shell)
}

fn sign(comp: &mut Compositor, shell: &mut Peer, sign: HelperSign) {
    shell.send(&Request::HelperSign(sign));
    shell.pump(comp);
    assert_eq!(shell.error(), None);
}

fn pixel(comp: &mut Compositor, x: u32, y: u32) -> u32 {
    comp.render_now();
    let f = comp.frame(OutputId(0)).unwrap();
    f.data()[(y * f.width() + x) as usize] & 0xff_ffff
}

#[test]
fn the_edges_glow_over_a_fullscreen_window_and_nowhere_else() {
    let (mut comp, mut shell) = setup();
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    let window = app.window(&mut comp, 1, GREY);
    app.send(&Request::SetState {
        surface: window,
        state: WindowState::Fullscreen,
    });
    app.pump(&mut comp);
    app.draw(&mut comp, window, GREY);
    let edges = [(400, 0), (400, 599), (0, 300), (799, 300), (0, 0)];
    let inside = [(400, 300), (400, 13), (786, 300)];
    let all = |comp: &mut Compositor| edges.map(|(x, y)| pixel(comp, x, y));
    assert_eq!(all(&mut comp), [GREY; 5]);
    sign(&mut comp, &mut shell, HelperSign::Glow(Glow::Works));
    let works = all(&mut comp);
    assert!(works.iter().all(|p| *p != GREY && *p == works[0]), "{works:x?}");
    assert_eq!(inside.map(|(x, y)| pixel(&mut comp, x, y)), [GREY; 3]);
    let faint = pixel(&mut comp, 400, 8);
    assert!(faint != GREY && faint != works[0], "it fades: {faint:x}");
    // what is drawn piece by piece is what a whole picture would be
    comp.state.damage_all();
    assert_eq!(all(&mut comp), works);
    sign(&mut comp, &mut shell, HelperSign::Glow(Glow::Listens));
    let listens = all(&mut comp);
    assert!(listens[0] != works[0] && listens[0] != GREY, "another colour");
    sign(&mut comp, &mut shell, HelperSign::Glow(Glow::Off));
    assert_eq!(all(&mut comp), [GREY; 5]);
}

#[test]
fn no_glow_around_a_system_dialog_or_on_a_locked_screen_and_no_app_sets_it() {
    let (mut comp, mut shell) = setup();
    sign(&mut comp, &mut shell, HelperSign::Glow(Glow::Works));
    assert_eq!(comp.state.glow(), Some(ColorRole::Accent));
    let mut system = Peer::hello_as(&mut comp, SYSTEM_UID);
    let dialog = system.window_role(&mut comp, 1, Role::SystemDialog, GREY);
    assert_eq!(comp.state.glow(), None, "the dialog's own frame alone");
    system.send(&Request::DestroySurface { surface: dialog });
    system.pump(&mut comp);
    assert_eq!(comp.state.glow(), Some(ColorRole::Accent), "it goes on");
    system.send(&Request::CreateSurface {
        surface: SurfaceId(2),
        role: Role::Lock,
    });
    system.pump(&mut comp);
    assert!(comp.state.locked() && comp.state.glow().is_none());
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    app.send(&Request::HelperSign(HelperSign::Glow(Glow::Off)));
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
}

#[test]
fn the_figure_stays_when_the_bar_hides_itself_and_a_menu_goes_with_it() {
    let (mut comp, mut shell) = setup();
    let popup = |shell: &mut Peer, comp: &mut Compositor, id: u32, x: i32, colour: u32| {
        let surface = SurfaceId(id);
        let (parent, y) = (BAR, -200);
        let role = Role::Popup { parent, x, y };
        shell.send(&Request::CreateSurface { surface, role });
        shell.pump(comp);
        shell.fill(comp, surface, 0, (60, 60), colour);
        surface
    };
    let figure = popup(&mut shell, &mut comp, 2, 600, 0x00_ff00);
    let menu = popup(&mut shell, &mut comp, 3, 0, 0xff_0000);
    let shown = |comp: &mut Compositor, colour: u32| {
        comp.render_now();
        let f = comp.frame(OutputId(0)).unwrap();
        f.data().iter().any(|p| p & 0xff_ffff == colour)
    };
    assert!(shown(&mut comp, 0x00_ff00) && shown(&mut comp, 0xff_0000));
    sign(&mut comp, &mut shell, HelperSign::Figure(figure));
    let hide = |hidden| Request::SetPanelHidden {
        surface: BAR,
        hidden,
    };
    shell.send(&hide(true));
    shell.pump(&mut comp);
    assert!(shown(&mut comp, 0x00_ff00), "the figure stays");
    assert!(!shown(&mut comp, 0xff_0000), "the menu goes with the bar");
    // it can still be pressed, the menu cannot
    let (x, y) = (600.0 + 30.0, 600.0 - 56.0 - 200.0 + 30.0);
    shell.events.clear();
    click(&mut comp, 30.0, y);
    click(&mut comp, x, y);
    shell.pump(&mut comp);
    let entered = shell.events.iter().filter_map(|e| match e {
        Event::PointerEnter { surface, .. } => Some(*surface),
        _ => None,
    });
    assert_eq!(entered.collect::<Vec<_>>(), [figure], "not {menu:?}");
    // the figure is gone: nothing is kept back for another popup of the same number
    shell.send(&Request::DestroySurface { surface: figure });
    shell.pump(&mut comp);
    popup(&mut shell, &mut comp, 2, 600, 0x00_ff00);
    assert!(!shown(&mut comp, 0x00_ff00));
    shell.send(&hide(false));
    shell.pump(&mut comp);
    assert!(shown(&mut comp, 0x00_ff00) && shown(&mut comp, 0xff_0000));
}
