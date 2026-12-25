//! What a page asks the person through the browser (OFFEN-PLAN 2.10b): its dialogs (`alert`,
//! `confirm`, `prompt`, the question before leaving), the list of a `<select>`, the choice of a
//! file for `<input type=file>`, and its context menu. The engine host reports them; the browser
//! draws them as its own dialogs and menus (a page never draws over the browser) and answers.

use super::TabId;

/// Most options of one `<select>` shown (a page with more shows the first ones).
pub const MAX_OPTIONS: usize = 256;
/// Longest label of an option in bytes (cut at a character boundary).
pub const MAX_OPTION_LABEL: usize = 160;
/// Most file types a page names for its file field.
pub const MAX_ACCEPT: usize = 32;
/// Most files handed to one file field.
pub const MAX_FILES: usize = 16;
/// Longest text a page copies that reaches the system's clipboard (bytes; one message of the
/// protocol is at most 64 KiB).
pub const MAX_COPIED: usize = 60_000;
/// Longest text of a dialog or a prompt's answer in bytes.
pub const MAX_DIALOG_TEXT: usize = 4096;

/// The kind of a page's dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    /// `alert`: a message and OK.
    Alert,
    /// `confirm`: OK or Cancel.
    Confirm,
    /// `prompt`: a line of text, OK or Cancel.
    Prompt,
    /// The page asks before it is left (unsaved input): Leave or Stay.
    BeforeUnload,
}

impl DialogKind {
    /// Wire code.
    pub fn code(self) -> u8 {
        match self {
            DialogKind::Alert => 0,
            DialogKind::Confirm => 1,
            DialogKind::Prompt => 2,
            DialogKind::BeforeUnload => 3,
        }
    }

    /// From a wire code.
    pub fn from_code(c: u8) -> Option<DialogKind> {
        Some(match c {
            0 => DialogKind::Alert,
            1 => DialogKind::Confirm,
            2 => DialogKind::Prompt,
            3 => DialogKind::BeforeUnload,
            _ => return None,
        })
    }
}

/// One option of a `<select>`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageOption {
    /// What the option says (page text, shown as data).
    pub label: String,
    /// It can be chosen.
    pub enabled: bool,
    /// It is the chosen one now.
    pub selected: bool,
    /// It is the heading of a group (`<optgroup>`), not an option.
    pub group: bool,
}

/// What a page asks.
#[derive(Debug, Clone, PartialEq)]
pub enum PageAsk {
    /// A dialog of the page.
    Dialog {
        /// Which.
        kind: DialogKind,
        /// The page's message (data).
        message: String,
        /// The prompt's preset answer.
        default: String,
    },
    /// The list of a `<select>`, opened at a point of the page (device pixels).
    Choose {
        /// The options.
        options: Vec<PageOption>,
        /// Where the list opens.
        x: f32,
        /// Where the list opens.
        y: f32,
    },
    /// A file for `<input type=file>`.
    Files {
        /// Several files may be chosen.
        multiple: bool,
        /// File types the page names (`image/*`, `.pdf`); empty: any.
        accept: Vec<String>,
    },
}

/// The person's answer to a [`PageAsk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageAnswer {
    /// The dialog: OK (or Leave) and, for a prompt, the text; `ok: false` is Cancel (or Stay).
    Dialog {
        /// OK.
        ok: bool,
        /// The prompt's text.
        text: String,
    },
    /// The option chosen (its index); `None`: closed without a choice.
    Choose(Option<u32>),
    /// The files chosen (paths the engine reads); empty: cancelled.
    Files(Vec<String>),
}

/// What a field of a form lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    /// It is empty.
    Empty,
    /// A box to tick is not ticked.
    Tick,
    /// None of several choices is taken.
    Choose,
    /// Nothing is chosen from a list.
    List,
    /// No file is chosen.
    File,
    /// It holds no e-mail address.
    Email,
    /// It holds no web address.
    Address,
    /// It does not look as the page wants it (detail: how, in the page's words, if it says so).
    Pattern,
    /// It has too few characters (detail: how many it needs).
    Short,
    /// It has too many characters (detail: how many it may have).
    Long,
    /// Its value is too small (detail: the smallest).
    Low,
    /// Its value is too large (detail: the largest).
    High,
    /// It holds no number.
    Number,
    /// Its value does not fit.
    Value,
    /// The page says it itself (detail: its words).
    Page,
}

impl FormKind {
    /// Every kind, in the order of the wire codes, which start at 1.
    pub const ALL: [FormKind; 15] = [
        FormKind::Empty,
        FormKind::Tick,
        FormKind::Choose,
        FormKind::List,
        FormKind::File,
        FormKind::Email,
        FormKind::Address,
        FormKind::Pattern,
        FormKind::Short,
        FormKind::Long,
        FormKind::Low,
        FormKind::High,
        FormKind::Number,
        FormKind::Value,
        FormKind::Page,
    ];

    /// Wire code.
    pub fn code(self) -> u8 {
        self as u8 + 1
    }

    /// From a wire code.
    pub fn from_code(c: u8) -> Option<FormKind> {
        let at = usize::from(c).checked_sub(1)?;
        Self::ALL.get(at).copied()
    }
}

/// Longest detail of a [`FormFault`] in bytes (a pattern's description, the page's own words).
pub const MAX_FORM_TEXT: usize = 300;

/// Why a form was not sent: what the first field lacks that is not filled in as the page wants
/// it. WebKit would say it in the page, in English: that is the language every page is told, and
/// a page can read the words (`validationMessage`). So the window says it, where no page reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormFault {
    /// What.
    pub kind: FormKind,
    /// A number, or words of the page (data).
    pub detail: String,
}

/// What is under the pointer when the page's context menu is asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageContext {
    /// The tab.
    pub tab: TabId,
    /// Where (device pixels of the page).
    pub x: u32,
    /// Where.
    pub y: u32,
    /// A link's address.
    pub link: Option<String>,
    /// A picture's address.
    pub image: Option<String>,
    /// A text field.
    pub editable: bool,
    /// Text is selected.
    pub selection: bool,
}

/// An editing command for the page's focused field or selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditCommand {
    /// Cut.
    Cut,
    /// Copy.
    Copy,
    /// Paste.
    Paste,
    /// Select all.
    SelectAll,
}

impl EditCommand {
    /// Every command, in wire order.
    pub const ALL: [EditCommand; 4] = [
        EditCommand::Cut,
        EditCommand::Copy,
        EditCommand::Paste,
        EditCommand::SelectAll,
    ];

    /// Wire code.
    pub fn code(self) -> u8 {
        match self {
            EditCommand::Cut => 0,
            EditCommand::Copy => 1,
            EditCommand::Paste => 2,
            EditCommand::SelectAll => 3,
        }
    }

    /// From a wire code.
    pub fn from_code(c: u8) -> Option<EditCommand> {
        Self::ALL.get(usize::from(c)).copied()
    }
}

/// `text` cut to at most `max` bytes on a character boundary.
pub fn cut(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}
