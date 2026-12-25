//! The desktop background (`appearance.wallpaper.*`): the system's picture "ultar-noir" – the
//! ground of the theme, quiet, so it never competes with the windows above it (docs/archiv/BRAND.md
//! §4) – or the person's own (`model::wallpaper`); the icons over it (`view::desk`) and the
//! system display in the opposite corner (`view::metrics`).

use super::{new_ui, Look, View};
use crate::model::{Desktop, Shape};
use std::rc::Rc;
use ultar_i18n::Translator;
use ultar_ui::canvas::Canvas;
use ultar_ui::geom::Size;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::UiError;

/// Puts the person's own picture, if there is one, behind the icons of the background `view`
/// of a screen of `pixels`.
pub fn dress(view: &mut View, d: &Desktop, pixels: (u32, u32)) {
    if let Some(own) = d.wallpaper() {
        let canvas = Canvas::from_bgrx(pixels.0, pixels.1, own.cover(pixels.0, pixels.1));
        // (a size no canvas takes: the system's picture stays)
        view.ui.set_background_picture(canvas.ok().map(Rc::new));
    }
}

/// The background of another display than the main one: the ground alone, no icons.
pub fn plain(look: Look, screen: Size, tr: &Translator) -> Result<View, UiError> {
    let mut ui = new_ui(look, screen, tr)?;
    ui.set_background(ColorRole::Ground);
    Ok(View::new(ui))
}

/// Builds the background for the whole screen; a calm ground (the product, not
/// its maker, owns the desktop), the shortcuts in what the bar and the dock leave free.
pub fn build(
    d: &Desktop,
    look: Look,
    screen: Size,
    shape: Shape,
    tr: &Translator,
) -> Result<View, UiError> {
    let mut ui = new_ui(look, screen, tr)?;
    ui.set_background(ColorRole::Ground);
    let (top, bottom) = if shape.is_top() {
        (
            crate::view::dock::TOP_HEIGHT,
            crate::view::dock::dock_panel(d.prefs.dock_size),
        )
    } else {
        (0.0, ultar_ui::tokens::size::BAR_HEIGHT)
    };
    ui.set_root_flex(Flex::column().cross(CrossAlign::Stretch));
    let root = ui.root();
    // Room of the bar and the dock above and below; the shortcuts in what is left.
    ui.add_sized(root, Flex::column(), Sizing::AUTO.with_height(top))?;
    // The overlay's own placement holds the system display: the top corner opposite the
    // icons.
    let opposite = if d.prefs.desk.corner.end() {
        MainAlign::Start
    } else {
        MainAlign::End
    };
    let area = ui.add_sized(root, Flex::stack().main(opposite), Sizing::grow(1))?;
    ui.add_sized(root, Flex::column(), Sizing::AUTO.with_height(bottom))?;
    let mut view = View::new(ui);
    let height = (screen.h - top - bottom).max(0.0);
    super::desk::shortcuts(&mut view, area, d, (look, height), tr)?;
    super::metrics::add(&mut view, area, d, tr)?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;
    use ultar_ui::tokens::ThemeKind;

    #[test]
    fn the_shortcuts_follow_what_is_installed() {
        let tr = crate::i18n::translator(Lang::En).expect("catalogs");
        let look = Look::new(Lang::En, ThemeKind::Dark);
        let mut d = Desktop::new(Lang::En);
        d.prefs.desk.metrics = true;
        let screen = Size::new(1280.0, 800.0);
        use crate::model::metrics::Gauge;
        use crate::model::places::DeskItem;
        use crate::view::Target;
        let targets = |v: &View| {
            v.targets
                .iter()
                .filter(|(_, t)| matches!(t, Target::Desk(_)))
                .map(|(_, t)| t.clone())
                .collect::<Vec<_>>()
        };
        let view = build(&d, look, screen, Shape::default(), &tr).expect("view");
        assert_eq!(targets(&view), vec![Target::Desk(DeskItem::Home)]);
        d.places.add("org.ultar.files");
        d.places.add("org.ultar.not.installed");
        let view = build(&d, look, screen, Shape::default(), &tr).expect("view");
        assert_eq!(
            targets(&view),
            vec![
                Target::Desk(DeskItem::Home),
                Target::Desk(DeskItem::Shortcut(0))
            ],
            "only installed apps are shown"
        );
        d.prefs.desk.shown = false;
        let view = build(&d, look, screen, Shape::TOP, &tr).expect("view");
        assert!(
            targets(&view).is_empty(),
            "desktop.icons.enabled off hides them"
        );
        assert!(
            view.node(&Target::MetricValue(Gauge::Cpu)).is_some(),
            "the system display stays"
        );
        d.prefs.desk.metrics = false;
        let view = build(&d, look, screen, Shape::TOP, &tr).expect("view");
        assert!(
            view.targets.is_empty(),
            "desktop.metrics.enabled off hides it"
        );
    }
}
