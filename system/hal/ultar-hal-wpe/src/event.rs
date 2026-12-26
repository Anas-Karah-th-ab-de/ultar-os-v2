//! What the engine reports: the plain event of the C layer (`UwEvent` in `shim/uw.h`), with its
//! texts copied out.

/// The kinds of [`Event`] (`UW_EVENT_*` in `shim/uw.h`).
pub mod kind {
    /// The browser socket can be read (or was closed).
    pub const SOCKET: u32 = 1;
    /// `tab` shows another address: `text` the address, `a` can go back, `b` can go forward.
    pub const NAVIGATED: u32 = 2;
    /// `tab` has another title: `text`.
    pub const TITLE: u32 = 3;
    /// `tab` loads: `a` still loading, `value` the share loaded (0 to 1).
    pub const PROGRESS: u32 = 4;
    /// `tab`: `a` the page came over a verified encrypted connection.
    pub const SECURITY: u32 = 5;
    /// `tab`: a rendered picture waits (`Wpe::tab_frame`).
    pub const FRAME: u32 = 6;
    /// `tab` asks for a right: `id` the request, `a` the right (1 camera, 2 microphone,
    /// 3 location, 4 notifications), `text` the host of the page.
    pub const PERMISSION: u32 = 7;
    /// A download waits for its file: `id`, `text` the address, `text2` the name the page
    /// suggests (not trusted).
    pub const DOWNLOAD_ASKED: u32 = 8;
    /// A download went on: `id`, `n0` bytes received, `n1` bytes expected (0 unknown).
    pub const DOWNLOAD_PROGRESS: u32 = 9;
    /// A download ended: `id`, `a` complete.
    pub const DOWNLOAD_FINISHED: u32 = 10;
    /// A page wants another tab: `tab` the opener, `text` the address.
    pub const NEW_TAB: u32 = 11;
    /// The page process of `tab` ended on its own.
    pub const CRASHED: u32 = 12;
    /// A text field of `tab`'s page got or lost the keyboard: `a` a field has it, `b` its kind
    /// (0 text, 2 password, 3 PIN, 4 phone, 5 number, 6 e-mail, 7 address, 8 search).
    pub const TEXT_FIELD: u32 = 13;
    /// A dialog of `tab`'s page: `id` the request, `a` 0 alert, 1 confirm, 2 prompt, 3 before
    /// leaving, `text` the message, `text2` the prompt's preset text.
    pub const DIALOG: u32 = 14;
    /// The list of a `<select>` of `tab`: `id` the request, `n0`/`n1` where (device pixels),
    /// `text` one option per line (a digit of flags – 1 enabled, 2 selected, 4 group heading –
    /// and the label).
    pub const OPTIONS: u32 = 15;
    /// A file field of `tab` asks for files: `id` the request, `a` several, `text` the
    /// accepted types, one per line.
    pub const FILES: u32 = 16;
    /// The context menu of `tab`'s page: `a` 1 editable, 2 selection, `n0`/`n1` where,
    /// `text` the link's address, `text2` the picture's address.
    pub const CONTEXT: u32 = 17;
    /// What a page copied into WebKit's clipboard ("Copy", Ctrl+C): `text`.
    pub const COPIED: u32 = 18;
    /// The content filter: `a` 0 none, 1 being compiled, 2 at work (`Wpe::filter`).
    pub const FILTER: u32 = 19;
    /// A page was not loaded in `tab` because its certificate is not taken: `text` its address,
    /// `a` what is wrong with it (bits of `GTlsCertificateFlags`), `n0`/`n1` since and until when
    /// it counts (seconds since 1970, 0 unknown).
    pub const CERTIFICATE: u32 = 20;
    /// A form of `tab`'s page was not sent: `a` what the field with the keyboard lacks (1 to 15,
    /// `shim/uw.h`), `text` a number or words of the page.
    pub const FORM: u32 = 21;
}

/// One thing that happened; which fields count depends on [`Event::kind`] (see [`kind`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Event {
    /// What happened (a constant of [`kind`]; other values are for newer layers and ignored).
    pub kind: u32,
    /// The tab it is about.
    pub tab: u32,
    /// A request or download number.
    pub id: u32,
    /// First flag or small number.
    pub a: u32,
    /// Second flag.
    pub b: u32,
    /// A share (0 to 1).
    pub value: f64,
    /// First byte count.
    pub n0: u64,
    /// Second byte count.
    pub n1: u64,
    /// First text (empty for none); bytes that are no UTF-8 are replaced.
    pub text: String,
    /// Second text.
    pub text2: String,
}
