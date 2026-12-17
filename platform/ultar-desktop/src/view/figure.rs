//! The helper's figure (HL-1): one round brick above every window – a click opens the
//! helper's sheet, a drag moves it. Its surface is a popup of the bar (above the app
//! windows, below system dialogs, the on-screen keyboard and the lock screen).

use super::geometry::{self, Placement};
use super::{new_ui, Look, Target, View};
use crate::model::{figure, Desktop};
use ultar_i18n::Translator;
use ultar_ui::geom::{Rect, Size};
use ultar_ui::layout::{CrossAlign, Flex, Padding};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Brick, BrickKind, FigureMood, Label, FIGURE_EDGE};

/// The tooltip and accessible name for how the helper is.
pub fn name_key(mood: FigureMood) -> &'static str {
    match mood {
        FigureMood::Rest => "desk.helper.figure",
        FigureMood::Working => "desk.helper.figure.working",
        FigureMood::Waiting => "desk.helper.figure.waiting",
        FigureMood::Incognito => "desk.helper.figure.incognito",
        FigureMood::Off => "desk.helper.figure.off",
    }
}

/// Builds the figure at `at` (top-left, screen points); `None` when it is not shown.
pub fn build(
    d: &Desktop,
    at: (f32, f32),
    look: Look,
    screen: Size,
    tr: &Translator,
) -> Result<Option<(View, Placement)>, UiError> {
    if !figure::shown(d) {
        return Ok(None);
    }
    let mood = figure::mood(d);
    let mut ui = new_ui(look, screen, tr)?;
    ui.set_transparent_background();
    ui.set_root_flex(Flex::column().cross(CrossAlign::Start));
    let root = ui.root();
    let mut view = View::new(ui);
    let brick = Brick::new(BrickKind::Figure(mood), Label::key(name_key(mood)));
    let id = view.ui.add(root, brick)?;
    view.ui.set_draggable(id, true)?;
    view.ui
        .set_tooltip(id, Some(Label::key("desk.helper.figure.tip")))?;
    view.mark(id, Target::HelperFigure);
    let rtl = look.lang.direction().is_rtl();
    let place = geometry::place(screen, Rect::new(at.0, at.1, FIGURE_EDGE, FIGURE_EDGE), rtl);
    view.ui
        .set_root_flex(Flex::column().cross(CrossAlign::Start).padding(Padding {
            start: Some(place.start),
            end: None,
            top: Some(place.top),
            bottom: None,
        }));
    view.ui.set_size(place.surface)?;
    Ok(Some((view, place)))
}
