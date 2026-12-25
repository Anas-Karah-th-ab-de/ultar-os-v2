//! The commands of the window: those of its bars, of the menu "More" and of the keys.

/// A command of the bars and keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// The picture before this one in the folder.
    Prev,
    /// The picture after this one.
    Next,
    /// Smaller.
    ZoomOut,
    /// Larger.
    ZoomIn,
    /// As large as the window allows.
    Fit,
    /// One window pixel per picture pixel.
    Actual,
    /// A quarter turn clockwise.
    Turn,
    /// Read the text in the picture.
    Text,
    /// The menu of the commands that have no button.
    More,
    /// Another picture, chosen in the system's picker.
    Open,
    /// The slide show of the folder.
    Show,
    /// Cut a part out of the picture.
    Cut,
    /// Save the cut or turned picture as a new file.
    Save,
    /// Take the last cut back.
    Undo,
    /// The picture as the background of the desktop.
    Background,
    /// Print the picture.
    Print,
    /// Give up a picture that takes too long to open.
    Stop,
}

impl Command {
    /// The commands of the bars, in their order.
    pub const ALL: [Command; 9] = [
        Command::Prev,
        Command::Next,
        Command::ZoomOut,
        Command::ZoomIn,
        Command::Fit,
        Command::Actual,
        Command::Turn,
        Command::Text,
        Command::More,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Command::Prev => "images.prev",
            Command::Next => "images.next",
            Command::ZoomOut => "images.zoom_out",
            Command::ZoomIn => "images.zoom_in",
            Command::Fit => "images.fit",
            Command::Actual => "images.actual",
            Command::Turn => "images.turn",
            Command::Text => "images.text",
            Command::More => "images.more",
            Command::Open => "images.open",
            Command::Show => "images.show",
            Command::Cut => "images.cut",
            Command::Save => "images.save",
            Command::Undo => "images.undo",
            Command::Background => "images.wallpaper",
            Command::Print => "print.open",
            Command::Stop => "images.cancel",
        }
    }
}
