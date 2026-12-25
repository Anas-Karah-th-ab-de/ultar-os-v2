//! In the middle of a free half: the windows that could fill it (draft board *WindowBeside*,
//! OFFEN-PLAN 11.12), each with the sign of its app.

use super::geometry::{self, Placement};
use super::{Look, Target, View};
use crate::model::beside::{candidates, Half};
use crate::model::Desktop;
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{size, Space, TypeSize};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, ListItem, Text};

/// Width of the card (as the quick settings), less in a narrow half.
const WIDTH: f32 = geometry::QUICK_WIDTH;
/// Rows visible at once, at most; the rest is scrolled to.
const VISIBLE: f32 = 6.0;

/// Builds the card; its place is the one in a display that is just the half.
pub fn build(
    d: &Desktop,
    half: Half,
    look: Look,
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let (w, h) = (half.size.0 as f32, half.size.1 as f32);
    let screen = Size::new(w, h + size::BAR_HEIGHT);
    let width = WIDTH.min(w - 2.0 * Space::S16.points());
    super::card_sheet(look, screen, width, tr, geometry::centred, |view, card| {
        let title = Label::key("desk.beside.title");
        let spec = TextSpec::new(TypeSize::S17).weight(Weight::Semibold);
        view.ui.add(card, Text::new(title.clone()).spec(spec))?;
        let windows = candidates(d, half.beside);
        let room = (h - 4.0 * size::ROW_MIN).max(size::ROW_MIN);
        let most = (VISIBLE * size::ROW_MIN).min(room);
        super::fitted::list(view, card, (title, most), |view, list| {
            for w in windows {
                let (icon, app) = crate::model::apps::named(&d.catalog, &w.app_id);
                let item = match w.title.trim() {
                    "" => ListItem::new(app),
                    title => ListItem::new(Label::data(title)).sublabel(app),
                };
                let item = view.ui.add(list, item.icon(icon))?;
                view.mark(item, Target::Window(w.id));
            }
            Ok(())
        })
    })
}
