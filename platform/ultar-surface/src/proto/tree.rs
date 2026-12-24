//! The operating tree of a window ("Bedienbaum": every text and control with its role, state
//! and place) on its way app → compositor → reader (OFFEN-PLAN 5.2a, 1.5, 1.9).
//!
//! Nobody asks an app directly and no app ever gets the tree of another one: the compositor
//! asks the client of a surface ([`TreeEvent::Wanted`]), checks what comes back and hands it
//! only to a client with one of two rights of the static rights file:
//! * [`Rights::SIGHT`](super::Rights::SIGHT) – the helper's look ([`TreeRequest::Look`]): once,
//!   only what is visible, never while the session is locked or a system dialog is open, never
//!   a window whose password field is typed in;
//! * [`Rights::SCREEN_READER`](super::Rights::SCREEN_READER) – the screen reader
//!   ([`TreeRequest::Watch`]): the surface that has the keys, again after every change, the lock
//!   screen and the system dialogs among them.
//!
//! A password field never has a value here: the app's side sends none, the encoder writes none
//! and the compositor drops one. An app that knows no trees (a foreign one) is asked nothing
//! ([`TreeRequest::Tell`]) and shows as [`TreeEnd::NoTree`].

use super::tree_roles::{TreeRole, TreeStates};
use super::types::{Modifiers, OutputId, Rect, SurfaceId};

/// Most nodes of one tree; the rest is cut off.
pub const MAX_TREE_NODES: usize = 4096;
/// Most nodes of one message.
pub const MAX_TREE_PART: usize = 256;
/// Most bytes of text in one message (a message ends early instead).
pub const MAX_TREE_PART_BYTES: usize = 256 * 1024;
/// Longest name, description, error or label of a node in bytes.
pub const MAX_TREE_TEXT: usize = 1024;
/// Longest value of a node in bytes.
pub const MAX_TREE_VALUE: usize = 4096;

/// One node: a widget, or a part of one that is reached by itself (a tab, a table cell). The
/// texts are the ones the app shows, in its language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    /// The widget: a number only the app understands, the same as long as the widget lives.
    pub node: u64,
    /// The part of the widget; `None`: the widget itself.
    pub part: Option<u32>,
    /// What it is.
    pub role: TreeRole,
    /// Its states.
    pub states: TreeStates,
    /// Where it is: logical points of the window's content.
    pub rect: Rect,
    /// Its name.
    pub name: String,
    /// Its value: the text of a field, the chosen option, a slider's number.
    pub value: String,
    /// Its explanation.
    pub description: String,
    /// Its error message.
    pub error: String,
    /// What names it from outside: the column of a cell, the settings row around a switch.
    pub label: String,
    /// Level of a tree item from 1; 0: none.
    pub level: u8,
    /// Position among its siblings and their count from 1; (0, 0): none.
    pub position: (u32, u32),
    /// Start and end of the selection in characters of `value`; both the caret when nothing is
    /// selected.
    pub caret: Option<(u32, u32)>,
}

impl TreeNode {
    /// A node of `role` with nothing else set.
    pub fn new(node: u64, role: TreeRole, rect: Rect) -> TreeNode {
        TreeNode {
            node,
            part: None,
            role,
            states: TreeStates::default(),
            rect,
            name: String::new(),
            value: String::new(),
            description: String::new(),
            error: String::new(),
            label: String::new(),
            level: 0,
            position: (0, 0),
            caret: None,
        }
    }

    /// The node without what must not be told: a password field has no value and no caret.
    #[must_use]
    pub fn without_secret(mut self) -> TreeNode {
        if self.role == TreeRole::PasswordField {
            self.value = String::new();
            self.caret = None;
        }
        self
    }

    /// Catalog keys of the states to speak: checked or on, open, selected, disabled, busy,
    /// invalid.
    pub fn state_keys(&self) -> Vec<&'static str> {
        let s = self.states;
        let switch = self.role == TreeRole::Switch;
        [
            (TreeStates::MIXED, "ui.state.mixed"),
            (
                TreeStates::CHECKED,
                if switch {
                    "ui.state.on"
                } else {
                    "ui.state.checked"
                },
            ),
            (
                TreeStates::UNCHECKED,
                if switch {
                    "ui.state.off"
                } else {
                    "ui.state.unchecked"
                },
            ),
            (TreeStates::OPEN, "ui.state.expanded"),
            (TreeStates::CLOSED, "ui.state.collapsed"),
            (TreeStates::SELECTED, "ui.state.selected"),
            (TreeStates::DISABLED, "ui.state.disabled"),
            (TreeStates::BUSY, "ui.state.busy"),
            (TreeStates::INVALID, "ui.state.invalid"),
        ]
        .into_iter()
        .filter(|(bit, _)| s.has(*bit))
        .map(|(_, key)| key)
        .collect()
    }

    /// Bytes of its texts (the size of a message).
    pub(super) fn text_bytes(&self) -> usize {
        self.name.len()
            + self.value.len()
            + self.description.len()
            + self.error.len()
            + self.label.len()
    }
}

/// What kind of surface a tree belongs to, as the compositor knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeSurface {
    /// A window of an app (or a menu of it).
    Window,
    /// A system dialog.
    Dialog,
    /// A panel of the shell (the bar).
    Panel,
    /// A sheet or menu of the shell.
    Sheet,
    /// The lock screen.
    Lock,
    /// The screen of an incoming call.
    Call,
    /// The on-screen keyboard.
    Keyboard,
    /// The desktop.
    Desktop,
    /// A notification above the windows.
    Notice,
}

impl TreeSurface {
    pub(super) const ALL: [TreeSurface; 9] = [
        TreeSurface::Window,
        TreeSurface::Dialog,
        TreeSurface::Panel,
        TreeSurface::Sheet,
        TreeSurface::Lock,
        TreeSurface::Call,
        TreeSurface::Keyboard,
        TreeSurface::Desktop,
        TreeSurface::Notice,
    ];
}

/// Whose tree it is: from the compositor, only the title is the app's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeWindow {
    /// The window's id as in the shell's window list; 0: not a window.
    pub window: u32,
    /// What kind of surface it is.
    pub kind: TreeSurface,
    /// Application id of the client (a hint, not an identity).
    pub app_id: String,
    /// The window's title.
    pub title: String,
    /// The content's place: logical points of the whole layout.
    pub area: Rect,
    /// The output it is on.
    pub output: OutputId,
    /// Device pixels per logical point there × 1000.
    pub scale_milli: u32,
}

/// How a message with nodes ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeEnd {
    /// More messages of this tree follow.
    More,
    /// The tree is complete.
    Last,
    /// The app has no tree (a foreign one).
    NoTree,
}

/// A piece of a tree on its way to the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeChunk {
    /// The number of the look it answers; 0: the tree of a watching screen reader.
    pub ask: u32,
    /// The tree's own number: the same in all its pieces, higher in every later tree.
    pub tree: u32,
    /// Whose tree it is.
    pub window: TreeWindow,
    /// Nodes in reading order.
    pub nodes: Vec<TreeNode>,
    /// Whether more follows.
    pub end: TreeEnd,
}

/// Where the helper looks. Points and rectangles are device pixels of an output, as in a
/// captured picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookAt {
    /// The window the person works in.
    Front,
    /// What is under the pointer: the nodes there, the outermost first.
    Pointer,
    /// What is at a point.
    Point {
        /// The output.
        output: OutputId,
        /// Column.
        x: u32,
        /// Row.
        y: u32,
    },
    /// What is in a rectangle, window by window from the front.
    Area {
        /// The output.
        output: OutputId,
        /// The rectangle.
        rect: Rect,
    },
}

/// How a look ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LookOutcome {
    /// Told: the trees came before.
    Seen,
    /// It is not the helper's to see (locked, a system dialog, a password, a sheet of the
    /// shell).
    Hidden,
    /// There is no window.
    Nothing,
}

/// What a reader does with a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeAction {
    /// Gives it the keyboard focus.
    Focus,
    /// Operates it, as a click in its middle would.
    Press,
    /// Scrolls it into view.
    Show,
}

/// The requests about trees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeRequest {
    /// An app's answer to [`TreeEvent::Wanted`]: a piece of its tree.
    Nodes {
        /// The surface.
        surface: SurfaceId,
        /// The number of the tree asked for.
        tree: u32,
        /// Nodes in reading order (at most [`MAX_TREE_PART`]).
        nodes: Vec<TreeNode>,
        /// Whether more follows.
        end: TreeEnd,
    },
    /// The helper looks once (needs [`Rights::SIGHT`](super::Rights::SIGHT)); answered by
    /// [`TreeEvent::Chunk`]s and one [`TreeEvent::Done`].
    Look {
        /// A number the answer repeats (not 0).
        ask: u32,
        /// Where.
        at: LookAt,
    },
    /// The screen reader reads along (needs
    /// [`Rights::SCREEN_READER`](super::Rights::SCREEN_READER)).
    Watch {
        /// On or off.
        on: bool,
        /// Keys pressed with exactly these modifiers are the reader's; 0: none.
        keys: Modifiers,
    },
    /// The screen reader operates a node of the surface it reads.
    Act {
        /// The number of the tree the node is from.
        tree: u32,
        /// The node.
        node: u64,
        /// Its part.
        part: Option<u32>,
        /// What to do.
        act: TreeAction,
    },
    /// This client answers [`TreeEvent::Wanted`] and [`TreeEvent::Act`] (sent after `Welcome`
    /// when it carries [`Rights::TREES`](super::Rights::TREES)).
    Tell,
}

/// The events about trees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeEvent {
    /// To an app: tell the tree of `surface` with [`TreeRequest::Nodes`].
    Wanted {
        /// The surface.
        surface: SurfaceId,
        /// The number to answer with; an earlier one is void.
        tree: u32,
        /// Not at once, but as soon as the tree differs from the one told last.
        change: bool,
    },
    /// To a reader: a piece of a tree.
    Chunk(Box<TreeChunk>),
    /// To a reader: the look is over (`ask` 0: the screen reader has nothing to read).
    Done {
        /// The number of the look.
        ask: u32,
        /// How it went.
        outcome: LookOutcome,
    },
    /// To an app: the screen reader operates a node of its tree.
    Act {
        /// The surface.
        surface: SurfaceId,
        /// The node.
        node: u64,
        /// Its part.
        part: Option<u32>,
        /// What to do.
        act: TreeAction,
        /// Serial of the person's key press, for requests made in response.
        serial: u32,
    },
    /// To the screen reader: a key of its own was pressed or repeats. `code` 0: some other key
    /// was pressed (never which) – what is being spoken is out of date.
    Key {
        /// Linux key code.
        code: u16,
        /// Modifiers held.
        modifiers: Modifiers,
        /// Serial of the press.
        serial: u32,
    },
}

/// A whole tree as a reader gets it together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WholeTree {
    /// The number of the look; 0: from watching.
    pub ask: u32,
    /// The tree's number (for [`TreeRequest::Act`]).
    pub tree: u32,
    /// Whose tree it is.
    pub window: TreeWindow,
    /// Its nodes in reading order.
    pub nodes: Vec<TreeNode>,
    /// `false`: the app has no tree.
    pub told: bool,
}

/// Puts the pieces of trees together.
#[derive(Debug, Default)]
pub struct TreeAssembly {
    open: Option<WholeTree>,
}

impl TreeAssembly {
    /// Takes the next piece; the whole tree with the last one. A piece of another tree starts
    /// again; what is over [`MAX_TREE_NODES`] is left out.
    pub fn take(&mut self, chunk: TreeChunk) -> Option<WholeTree> {
        let mut whole = match self.open.take() {
            Some(open) if open.tree == chunk.tree && open.ask == chunk.ask => open,
            _ => WholeTree {
                ask: chunk.ask,
                tree: chunk.tree,
                window: chunk.window.clone(),
                nodes: Vec::new(),
                told: true,
            },
        };
        whole.window = chunk.window;
        let room = MAX_TREE_NODES.saturating_sub(whole.nodes.len());
        whole.nodes.extend(chunk.nodes.into_iter().take(room));
        match chunk.end {
            TreeEnd::More => {
                self.open = Some(whole);
                None
            }
            TreeEnd::Last => Some(whole),
            TreeEnd::NoTree => {
                whole.told = false;
                Some(whole)
            }
        }
    }
}

/// `nodes` in messages: at most [`MAX_TREE_NODES`] in all, [`MAX_TREE_PART`] and
/// [`MAX_TREE_PART_BYTES`] each; an empty tree is one empty message.
pub fn tree_parts(mut nodes: Vec<TreeNode>) -> Vec<(Vec<TreeNode>, TreeEnd)> {
    nodes.truncate(MAX_TREE_NODES);
    let mut parts: Vec<Vec<TreeNode>> = vec![Vec::new()];
    let mut bytes = 0;
    for node in nodes {
        let more = node.text_bytes();
        let full = parts
            .last()
            .is_some_and(|p| p.len() >= MAX_TREE_PART || bytes + more > MAX_TREE_PART_BYTES);
        if full {
            parts.push(Vec::new());
            bytes = 0;
        }
        bytes += more;
        if let Some(part) = parts.last_mut() {
            part.push(node);
        }
    }
    let last = parts.len() - 1;
    parts
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            let end = if i == last {
                TreeEnd::Last
            } else {
                TreeEnd::More
            };
            (part, end)
        })
        .collect()
}
