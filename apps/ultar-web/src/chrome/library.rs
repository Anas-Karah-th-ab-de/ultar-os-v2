//! The library (board *BrowserLibrary*, OFFEN-PLAN 11.8): a sheet with the bookmarks and the
//! history. Both are searched as the person types; a click on a page opens it, the menu of its
//! row opens it in a new tab, copies its address, renames a bookmark or removes it. The history
//! stands under "today", "yesterday" …, and the last hour, today or all of it is forgotten at
//! once.

use super::panels::{self, quiet, sheet_rows, small};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Dialog, EmptyState, IconButton, Label, ListItem, Menu, MenuItem, Scroll,
    SearchField, Select, Tabs, TextField,
};

/// Row menu: open in a new tab.
pub const ROW_NEW_TAB: u32 = 20;
/// Row menu: copy the address.
pub const ROW_COPY: u32 = 21;
/// Row menu: rename the bookmark.
pub const ROW_RENAME: u32 = 22;
/// Row menu: remove the page from the list.
pub const ROW_REMOVE: u32 = 23;

/// Longest text of the search.
const MAX_QUERY: usize = 200;

/// Which list the sheet shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shelf {
    /// The pages the person keeps.
    #[default]
    Bookmarks,
    /// The pages visited.
    History,
}

impl Shelf {
    /// The lists in the order of the tabs.
    pub const ALL: [Shelf; 2] = [Shelf::Bookmarks, Shelf::History];

    fn key(self) -> &'static str {
        match self {
            Shelf::Bookmarks => "web.menu.bookmarks",
            Shelf::History => "web.menu.history",
        }
    }
}

/// How much of the history is forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Span {
    /// The last hour.
    #[default]
    Hour,
    /// Since midnight.
    Today,
    /// All of it.
    All,
}

impl Span {
    /// The spans in the order of the choice.
    pub const ALL: [Span; 3] = [Span::Hour, Span::Today, Span::All];

    fn key(self) -> &'static str {
        match self {
            Span::Hour => "web.library.span.hour",
            Span::Today => "web.library.span.today",
            Span::All => "web.library.span.all",
        }
    }
}

/// One page of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Its address.
    pub url: String,
    /// Its name as shown.
    pub name: String,
    /// The heading it stands under (a catalog key).
    pub heading: Option<&'static str>,
}

/// What the list shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    /// The pages.
    pub pages: Vec<Page>,
    /// How many more there are.
    pub more: usize,
    /// Something was typed into the search.
    pub searched: bool,
}

/// A page of the list with its nodes.
#[derive(Debug, Clone)]
pub struct Row {
    /// The page: a click opens it.
    pub open: NodeId,
    /// The menu of the row.
    pub menu: NodeId,
    /// Its address.
    pub url: String,
}

/// The bookmark whose name is being changed.
#[derive(Debug, Clone)]
pub struct Renaming {
    /// Its address.
    pub url: String,
    /// The field with the name.
    pub field: NodeId,
    /// Keep the name.
    pub save: NodeId,
    /// Leave it.
    pub cancel: NodeId,
}

/// The nodes of the sheet.
#[derive(Debug, Clone)]
pub struct LibrarySheet {
    /// The sheet.
    pub dialog: NodeId,
    /// The list shown.
    pub shelf: Shelf,
    /// Bookmarks or history.
    pub tabs: NodeId,
    /// The search.
    pub search: NodeId,
    scroll: NodeId,
    list: NodeId,
    /// The pages.
    pub rows: Vec<Row>,
    /// The name being changed.
    pub renaming: Option<Renaming>,
    /// How much of the history to forget, and the button that does.
    pub forget: Option<(NodeId, NodeId)>,
    /// Close.
    pub close: NodeId,
}

impl LibrarySheet {
    /// The sheet fits the window also after that got another width.
    pub fn fit(&self, ui: &mut Ui) -> Result<(), UiError> {
        panels::fit_sheet(ui, self.scroll)
    }
}

/// Opens the sheet with `shelf` shown.
pub fn open(ui: &mut Ui, shelf: Shelf, listed: &Listed) -> Result<LibrarySheet, UiError> {
    let root = ui.root();
    let dialog = ui.add(root, Dialog::sheet(Label::key("web.library.title")))?;
    let names = Shelf::ALL.map(|s| Label::key(s.key()));
    let at = Shelf::ALL.iter().position(|s| *s == shelf);
    let tabs = Tabs::new(Label::key("web.library.title"), names.to_vec());
    let tabs = ui.add(dialog, tabs.selected(at.unwrap_or(0)))?;
    let search = SearchField::new(Label::key("web.library.search"))
        .placeholder(Label::key("web.library.search"))
        .max_len(MAX_QUERY);
    let search = ui.add(dialog, search)?;
    let scroll = Scroll::new().name(Label::key(shelf.key()));
    let scroll = ui.add_sized(dialog, scroll, sheet_rows(ui))?;
    let list = ui.add(scroll, Flex::column().gap(Space::S4))?;
    let (mut forget, mut end) = (None, None);
    if shelf == Shelf::History {
        let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center).wrap();
        let row = if super::bars::compact(ui) {
            ui.add(dialog, row)?
        } else {
            // "Forget" at the start and "Close" at the end of one row; where the words are too long
            // for that, "Forget" goes on below its time
            let both = ui.add(dialog, Flex::row().gap(Space::S8).cross(CrossAlign::End))?;
            end = Some(both);
            ui.add_sized(both, row, Sizing::grow(1))?
        };
        let spans = Span::ALL.map(|s| Label::key(s.key())).to_vec();
        let span = ui.add(row, Select::new(Label::key("web.library.span"), spans))?;
        let button = Button::new(Label::key("web.library.forget")).variant(ButtonVariant::Danger);
        forget = Some((span, ui.add(row, button)?));
    }
    let end = match end {
        Some(row) => row,
        None => ui.add(dialog, Flex::row().main(MainAlign::End))?,
    };
    let close = ui.add(end, Button::new(Label::key("web.settings.close")))?;
    ui.set_cancel_action(dialog, Some(close))?;
    let mut sheet = LibrarySheet {
        dialog,
        shelf,
        tabs,
        search,
        scroll,
        list,
        rows: Vec::new(),
        renaming: None,
        forget,
        close,
    };
    fill(ui, &mut sheet, listed, None)?;
    ui.open_dialog(dialog)?;
    let _ = ui.focus(search);
    Ok(sheet)
}

/// Builds the pages of the list anew; `renaming`: the address of the bookmark whose name is
/// being changed.
pub fn fill(
    ui: &mut Ui,
    sheet: &mut LibrarySheet,
    listed: &Listed,
    renaming: Option<&str>,
) -> Result<(), UiError> {
    ui.remove(sheet.list)?;
    sheet.list = ui.add(sheet.scroll, Flex::column().gap(Space::S4))?;
    sheet.rows.clear();
    sheet.renaming = None;
    if listed.pages.is_empty() {
        let key = match (listed.searched, sheet.shelf) {
            (true, _) => "web.library.not_found",
            (false, Shelf::Bookmarks) => "web.library.no_bookmarks",
            (false, Shelf::History) => "web.menu.history_empty",
        };
        let icon = match sheet.shelf {
            Shelf::Bookmarks => IconId::PlaceDocuments,
            Shelf::History => IconId::Clock,
        };
        ui.add(sheet.list, EmptyState::new(icon, Label::key(key)))?;
        return Ok(());
    }
    let mut heading = None;
    for page in &listed.pages {
        if page.heading != heading {
            heading = page.heading;
            if let Some(key) = heading {
                ui.add(sheet.list, small(Label::key(key)))?;
            }
        }
        if renaming == Some(page.url.as_str()) {
            sheet.renaming = Some(rename(ui, sheet.list, page)?);
        } else {
            let row = row(ui, sheet.list, page)?;
            ui.set_context_menu(row.open, Some(row_menu(sheet.shelf)))?;
            sheet.rows.push(row);
        }
    }
    if listed.more > 0 {
        let count = listed.more.to_string();
        let more = Label::key_with("web.library.more", &[("count", &count)]);
        ui.add(sheet.list, small(more))?;
    }
    Ok(())
}

fn row(ui: &mut Ui, list: NodeId, page: &Page) -> Result<Row, UiError> {
    let address = Label::data(&crate::url::readable(&page.url));
    let item = ListItem::new(Label::data(&page.name)).sublabel(address);
    let open = ui.add(list, item)?;
    let name = Label::key_with("web.library.row", &[("name", &page.name)]);
    let menu = ui.add(open, IconButton::new(IconId::More, name))?;
    Ok(Row {
        open,
        menu,
        url: page.url.clone(),
    })
}

/// The row of a bookmark while its name is changed.
fn rename(ui: &mut Ui, list: NodeId, page: &Page) -> Result<Renaming, UiError> {
    let column = ui.add(list, Flex::column().gap(Space::S8))?;
    let name = TextField::new(Label::key("web.library.name")).labelled();
    let field = ui.add(column, name.text(&page.name))?;
    let end = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
    let row = ui.add(column, end)?;
    let cancel = ui.add(row, quiet("web.library.cancel"))?;
    let save = Button::new(Label::key("web.library.save")).variant(ButtonVariant::Primary);
    let save = ui.add(row, save)?;
    let _ = ui.focus(field);
    Ok(Renaming {
        url: page.url.clone(),
        field,
        save,
        cancel,
    })
}

/// The menu of a row of `shelf`.
pub fn row_menu(shelf: Shelf) -> Menu {
    let item = |id, key: &str| MenuItem::new(id, Label::key(key));
    let mut items = vec![
        item(ROW_NEW_TAB, "web.library.new_tab").icon(IconId::Plus),
        item(ROW_COPY, "web.library.copy").icon(IconId::Copy),
    ];
    let remove = if shelf == Shelf::Bookmarks {
        items.push(item(ROW_RENAME, "web.library.rename"));
        "web.menu.bookmark_remove"
    } else {
        "web.library.forget_page"
    };
    items.push(item(ROW_REMOVE, remove).icon(IconId::Trash).separated());
    Menu::new(items)
}
