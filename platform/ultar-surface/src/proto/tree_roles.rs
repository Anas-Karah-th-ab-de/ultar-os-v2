//! What a node of the operating tree ([`super::tree`]) is and the states it can have. The words
//! are those of the toolkit (`ultar_ui::ui::Role`), so its catalog keys speak them.

macro_rules! roles {
    ($($(#[$doc:meta])* $name:ident = $word:literal),+ $(,)?) => {
        /// What a node is. The wire carries the position in [`TreeRole::ALL`]: new roles go to
        /// the end.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum TreeRole {
            $($(#[$doc])* $name),+
        }

        impl TreeRole {
            /// All roles, in the order of their numbers on the wire.
            pub const ALL: &'static [TreeRole] = &[$(TreeRole::$name),+];

            /// The role as a plain English word (`button`, `text_field`).
            pub const fn word(self) -> &'static str {
                match self {
                    $(TreeRole::$name => $word),+
                }
            }

            /// Catalog key of the role's spoken name (`ui.role.button`).
            pub const fn name_key(self) -> &'static str {
                match self {
                    $(TreeRole::$name => concat!("ui.role.", $word)),+
                }
            }
        }
    };
}

roles! {
    /// A card grouping other nodes.
    Group = "group",
    /// Static text.
    Text = "text",
    /// A picture or a named icon.
    Image = "image",
    /// A button.
    Button = "button",
    /// An on/off switch.
    Switch = "switch",
    /// A select.
    Select = "select",
    /// A slider.
    Slider = "slider",
    /// A text field.
    TextField = "text_field",
    /// A settings row.
    Row = "row",
    /// A badge.
    Badge = "badge",
    /// A progress bar.
    Progress = "progress",
    /// A checkbox.
    Checkbox = "checkbox",
    /// A radio group.
    RadioGroup = "radio_group",
    /// A tab bar.
    TabList = "tab_list",
    /// A warning or error that interrupts.
    Alert = "alert",
    /// A message that does not interrupt.
    Status = "status",
    /// A list.
    List = "list",
    /// A list item.
    ListItem = "list_item",
    /// A scroll container.
    ScrollArea = "scroll_area",
    /// A dialog, sheet or panel.
    Dialog = "dialog",
    /// A search field.
    SearchField = "search_field",
    /// An open menu level.
    Menu = "menu",
    /// A command of an open menu.
    MenuItem = "menu_item",
    /// One option of a radio group.
    Radio = "radio",
    /// One tab.
    Tab = "tab",
    /// One option of an open select.
    Option = "option",
    /// A password field (its value is never told).
    PasswordField = "password_field",
    /// A dialog about something serious.
    AlertDialog = "alert_dialog",
    /// A table.
    Table = "table",
    /// The header of a table column.
    ColumnHeader = "column_header",
    /// A row of a table.
    TableRow = "table_row",
    /// A tree.
    Tree = "tree",
    /// An item of a tree.
    TreeItem = "tree_item",
    /// The navigation list of a sidebar.
    Navigation = "navigation",
    /// A header bar.
    Banner = "banner",
    /// A cell of a table row.
    Cell = "cell",
    /// Text an app draws itself (editor, terminal, reader): its lines follow as `Text` parts.
    Document = "document",
}

/// The states of a node (bit set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TreeStates(pub u32);

impl TreeStates {
    /// Has the keyboard focus (for parts: the part the keyboard is on).
    pub const FOCUSED: u32 = 1;
    /// The keyboard focus can reach it.
    pub const FOCUSABLE: u32 = 2;
    /// Cannot be operated.
    pub const DISABLED: u32 = 4;
    /// Is held down, or a toggle button that is on.
    pub const PRESSED: u32 = 8;
    /// Waits for a result.
    pub const BUSY: u32 = 16;
    /// Holds an invalid value.
    pub const INVALID: u32 = 32;
    /// Checked, on.
    pub const CHECKED: u32 = 64;
    /// Can be checked and is not; off.
    pub const UNCHECKED: u32 = 128;
    /// A check box that stands for several things, some of them checked.
    pub const MIXED: u32 = 256;
    /// Opened (select, menu item with a submenu, tree item).
    pub const OPEN: u32 = 512;
    /// Can be opened and is closed.
    pub const CLOSED: u32 = 1024;
    /// Selected.
    pub const SELECTED: u32 = 2048;
    /// Not in view: scrolled out, or outside the window.
    pub const OFFSCREEN: u32 = 4096;
    /// Every bit that has a meaning.
    pub const KNOWN: u32 = 8191;

    /// True if the bit is set.
    pub const fn has(self, bit: u32) -> bool {
        self.0 & bit != 0
    }

    /// These states and `bit`, if `on`.
    #[must_use]
    pub const fn with(self, bit: u32, on: bool) -> TreeStates {
        if on {
            TreeStates(self.0 | bit)
        } else {
            self
        }
    }
}
