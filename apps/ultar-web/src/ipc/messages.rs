//! The messages of the engine-host protocol (kinds 1–22 commands, events from 101).

use super::codec::{Reader, Writer};
use super::{DecodeError, MAX_SIDE};
use crate::engine::certificate::BadCertificate;
use crate::engine::page_ui::MAX_COPIED;
use crate::engine::{
    DownloadId, EngineEvent, Filter, FrameDamage, KeyInput, PermissionKind, PointerInput,
    RequestId, TabId,
};

/// Version the host announces in [`HostEvent::Ready`].
/// 3 (22.12.2026): commands 17–19 (answers to a page, editing, a download, `page_ui.rs`) and 20, the zoom
/// of a page (board BrowserMenu, `browser.zoom`).
/// 4 (24.12.2026): command 21, text put into a page's field as a paste (OFFEN-PLAN 2.10b).
/// 5 (25.12.2026): event 121, whether the list against ads and trackers is at work; the host says
/// it right after `Ready`, and again when it changes.
/// 6 (25.12.2026): command 22, a tab for the pages of one address in the home network
/// (OFFEN-PLAN 2.10b).
/// 7 (25.12.2026): events 122, a certificate the engine does not take and why (OFFEN-PLAN 2.25), and
/// 123, what a field of a form lacks (2.26). An older host says neither: the window has no reason
/// to name then, and WebKit's own words stand in the page.
pub const PROTOCOL_VERSION: u16 = 7;
/// The oldest host the browser works with: the bundle with the host is built apart from the
/// browser; what came later is asked only of a host that knows it.
pub const OLDEST_HOST: u16 = 3;
/// The version that knows [`Command::Insert`].
pub const INSERT_SINCE: u16 = 4;
/// The version that says whether its list is at work ([`EngineEvent::Filter`]).
pub const FILTER_SINCE: u16 = 5;
/// The version that knows [`Command::HomeTab`].
pub const HOME_SINCE: u16 = 6;

/// A command from the browser to the host.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Make a tab (`private`: ephemeral session).
    CreateTab(TabId, bool),
    /// Close a tab.
    CloseTab(TabId),
    /// Load an address.
    Load(TabId, String),
    /// History back.
    Back(TabId),
    /// History forward.
    Forward(TabId),
    /// Reload.
    Reload(TabId),
    /// Stop loading.
    Stop(TabId),
    /// Page size in device pixels and scale.
    Resize(TabId, u32, u32, f32),
    /// Show or hide.
    Visible(TabId, bool),
    /// Pointer input.
    Pointer(TabId, PointerInput),
    /// Key input.
    Key(TabId, KeyInput),
    /// Tracking protection on/off for the tab.
    Protection(TabId, bool),
    /// Answer to a permission request.
    Permission(RequestId, bool),
    /// Cancel a download.
    CancelDownload(DownloadId),
    /// The browser has read the tab's frame; the host may render the next one.
    FrameDone(TabId),
    /// End the host.
    Quit,
    /// The answer to a page's question (`EngineEvent::PageAsk`).
    PageAnswer(RequestId, crate::engine::page_ui::PageAnswer),
    /// An editing command for a tab's focused field or selection.
    Edit(TabId, crate::engine::page_ui::EditCommand),
    /// Download an address of the tab's page (the context menu's "save picture").
    Download(TabId, String),
    /// The zoom of the tab's page in percent ([`ZOOM_MIN`]..=[`ZOOM_MAX`]).
    Zoom(TabId, u16),
    /// Text for the focused field of the tab's page, put in as a paste does (line breaks
    /// stay where the field has several lines).
    Insert(TabId, String),
    /// Make a tab for one address in the home network: a session of its own that keeps nothing,
    /// with the gate on this port of 127.0.0.1 as its only way out.
    HomeTab(TabId, u16),
}

/// The smallest zoom of a page in percent.
pub const ZOOM_MIN: u16 = 30;
/// The largest zoom of a page in percent.
pub const ZOOM_MAX: u16 = 300;

fn pointer_fields(p: PointerInput) -> (u8, u8, f32, f32, f32, f32) {
    match p {
        PointerInput::Move { x, y } => (0, 0, x, y, 0.0, 0.0),
        PointerInput::Down { x, y, button } => (1, button, x, y, 0.0, 0.0),
        PointerInput::Up { x, y, button } => (2, button, x, y, 0.0, 0.0),
        PointerInput::Scroll { x, y, dx, dy } => (3, 0, x, y, dx, dy),
    }
}

impl Command {
    /// The framed bytes.
    pub fn encode(&self) -> Vec<u8> {
        let tab = |k: u8, t: TabId| Writer::new(k).u32(t.0);
        match self {
            Command::CreateTab(t, p) => tab(1, *t).u8(u8::from(*p)),
            Command::CloseTab(t) => tab(2, *t),
            Command::Load(t, url) => tab(3, *t).str(url),
            Command::Back(t) => tab(4, *t),
            Command::Forward(t) => tab(5, *t),
            Command::Reload(t) => tab(6, *t),
            Command::Stop(t) => tab(7, *t),
            Command::Resize(t, w, h, s) => tab(8, *t).u32(*w).u32(*h).f32(*s),
            Command::Visible(t, v) => tab(9, *t).u8(u8::from(*v)),
            Command::Pointer(t, p) => {
                let (k, b, x, y, dx, dy) = pointer_fields(*p);
                tab(10, *t).u8(k).u8(b).f32(x).f32(y).f32(dx).f32(dy)
            }
            Command::Key(t, k) => tab(11, *t)
                .u16(k.code)
                .u32(k.character)
                .u8(k.modifiers)
                .u8(u8::from(k.pressed)),
            Command::Protection(t, on) => tab(12, *t).u8(u8::from(*on)),
            Command::Permission(r, a) => Writer::new(13).u32(r.0).u8(u8::from(*a)),
            Command::CancelDownload(d) => Writer::new(14).u32(d.0),
            Command::FrameDone(t) => tab(15, *t),
            Command::Quit => Writer::new(16),
            Command::PageAnswer(r, a) => super::page_ui::encode_answer(*r, a),
            Command::Edit(t, c) => super::page_ui::encode_edit(*t, *c),
            Command::Download(t, url) => tab(19, *t).str(url),
            Command::Zoom(t, p) => tab(20, *t).u16(*p),
            Command::Insert(t, text) => tab(21, *t).long_str(text, MAX_COPIED),
            Command::HomeTab(t, gate) => tab(22, *t).u16(*gate),
        }
        .finish()
    }

    /// Decodes the payload of command `kind` (the engine host's side of [`Command::encode`]).
    pub fn decode(kind: u8, payload: &[u8]) -> Result<Command, DecodeError> {
        let mut r = Reader::new(payload);
        let command = match kind {
            1..=12 | 15 => decode_tab_command(kind, TabId(r.u32()?), &mut r)?,
            13 => Command::Permission(RequestId(r.u32()?), r.flag()?),
            14 => Command::CancelDownload(DownloadId(r.u32()?)),
            16 => Command::Quit,
            17 => {
                let (request, answer) = super::page_ui::decode_answer(&mut r)?;
                Command::PageAnswer(request, answer)
            }
            18 => {
                let (tab, command) = super::page_ui::decode_edit(&mut r)?;
                Command::Edit(tab, command)
            }
            19 => Command::Download(TabId(r.u32()?), r.str()?),
            20 => {
                let (t, percent) = (TabId(r.u32()?), r.u16()?);
                if !(ZOOM_MIN..=ZOOM_MAX).contains(&percent) {
                    return Err(DecodeError::BadValue);
                }
                Command::Zoom(t, percent)
            }
            21 => Command::Insert(TabId(r.u32()?), r.long_str(MAX_COPIED)?),
            22 => match (TabId(r.u32()?), r.u16()?) {
                (_, 0) => return Err(DecodeError::BadValue),
                (tab, gate) => Command::HomeTab(tab, gate),
            },
            k => return Err(DecodeError::UnknownKind(k)),
        };
        r.end()?;
        Ok(command)
    }
}

fn decode_pointer(r: &mut Reader<'_>) -> Result<PointerInput, DecodeError> {
    let (kind, button) = (r.u8()?, r.u8()?);
    let (x, y, dx, dy) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
    Ok(match kind {
        0 => PointerInput::Move { x, y },
        1 => PointerInput::Down { x, y, button },
        2 => PointerInput::Up { x, y, button },
        3 => PointerInput::Scroll { x, y, dx, dy },
        _ => return Err(DecodeError::BadValue),
    })
}

/// Commands 1–12 and 15: those that name a tab first.
fn decode_tab_command(kind: u8, t: TabId, r: &mut Reader<'_>) -> Result<Command, DecodeError> {
    Ok(match kind {
        1 => Command::CreateTab(t, r.flag()?),
        2 => Command::CloseTab(t),
        3 => Command::Load(t, r.str()?),
        4 => Command::Back(t),
        5 => Command::Forward(t),
        6 => Command::Reload(t),
        7 => Command::Stop(t),
        8 => {
            let (w, h, s) = (r.u32()?, r.u32()?, r.f32()?);
            // 0 × 0 is a hidden window; the host keeps the last size then
            let valid = w <= MAX_SIDE && h <= MAX_SIDE && s > 0.0 && s <= 8.0;
            if !valid {
                return Err(DecodeError::BadValue);
            }
            Command::Resize(t, w, h, s)
        }
        9 => Command::Visible(t, r.flag()?),
        10 => Command::Pointer(t, decode_pointer(r)?),
        11 => {
            let (code, character, modifiers) = (r.u16()?, r.u32()?, r.u8()?);
            Command::Key(
                t,
                KeyInput {
                    code,
                    character,
                    modifiers,
                    pressed: r.flag()?,
                },
            )
        }
        12 => Command::Protection(t, r.flag()?),
        _ => Command::FrameDone(t),
    })
}

/// An event from the host.
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    /// The host is up and speaks this protocol version.
    Ready(u16),
    /// A new frame buffer for a tab (the descriptor comes with the message):
    /// width, height, stride in bytes.
    Buffer(TabId, u32, u32, u32),
    /// Everything else maps to an engine event.
    Engine(EngineEvent),
}

impl HostEvent {
    /// Decodes the payload of message `kind`.
    pub fn decode(kind: u8, payload: &[u8]) -> Result<HostEvent, DecodeError> {
        let mut r = Reader::new(payload);
        let event = match kind {
            101 => HostEvent::Ready(r.u16()?),
            106 => {
                let (tab, w, h, stride) = (TabId(r.u32()?), r.u32()?, r.u32()?, r.u32()?);
                let valid = (1..=MAX_SIDE).contains(&w)
                    && (1..=MAX_SIDE).contains(&h)
                    && u64::from(stride) >= u64::from(w) * 4
                    && stride <= MAX_SIDE * 4 + 64;
                if !valid {
                    return Err(DecodeError::BadValue);
                }
                HostEvent::Buffer(tab, w, h, stride)
            }
            _ => HostEvent::Engine(decode_engine(kind, &mut r)?),
        };
        r.end()?;
        Ok(event)
    }

    /// The framed bytes (used by tests and by in-process hosts).
    pub fn encode(&self) -> Vec<u8> {
        match self {
            HostEvent::Ready(v) => Writer::new(101).u16(*v).finish(),
            HostEvent::Buffer(t, w, h, s) => {
                Writer::new(106).u32(t.0).u32(*w).u32(*h).u32(*s).finish()
            }
            HostEvent::Engine(e) => encode_engine(e).finish(),
        }
    }
}

/// Kinds 107 (frame, checked damage) and 108 (permission request).
fn decode_frame_or_permission(kind: u8, r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    Ok(match kind {
        107 => {
            let tab = TabId(r.u32()?);
            let damage = FrameDamage {
                x0: r.u32()?,
                y0: r.u32()?,
                x1: r.u32()?,
                y1: r.u32()?,
            };
            if damage.x0 >= damage.x1
                || damage.y0 >= damage.y1
                || damage.x1 > MAX_SIDE
                || damage.y1 > MAX_SIDE
            {
                return Err(DecodeError::BadValue);
            }
            EngineEvent::Frame { tab, damage }
        }
        108 => {
            let (tab, request) = (TabId(r.u32()?), RequestId(r.u32()?));
            let kind = PermissionKind::from_code(r.u8()?).ok_or(DecodeError::BadValue)?;
            EngineEvent::Permission {
                tab,
                request,
                kind,
                host: r.str()?,
            }
        }
        k => return Err(DecodeError::UnknownKind(k)),
    })
}

fn decode_engine(kind: u8, r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    Ok(match kind {
        102 => {
            let tab = TabId(r.u32()?);
            let (can_back, can_forward) = (r.flag()?, r.flag()?);
            EngineEvent::Navigated {
                tab,
                url: r.str()?,
                can_back,
                can_forward,
            }
        }
        103 => EngineEvent::Title {
            tab: TabId(r.u32()?),
            title: r.str()?,
        },
        104 => {
            let (tab, loading, progress) = (TabId(r.u32()?), r.flag()?, r.f32()?);
            if !(0.0..=1.0).contains(&progress) {
                return Err(DecodeError::BadValue);
            }
            EngineEvent::Progress {
                tab,
                loading,
                progress,
            }
        }
        105 => EngineEvent::Security {
            tab: TabId(r.u32()?),
            secure: r.flag()?,
        },
        107 | 108 => decode_frame_or_permission(kind, r)?,
        109 => EngineEvent::Blocked {
            tab: TabId(r.u32()?),
            count: r.u32()?,
        },
        110 => EngineEvent::DownloadStarted {
            download: DownloadId(r.u32()?),
            url: r.str()?,
            name: r.str()?,
        },
        111 => EngineEvent::DownloadProgress {
            download: DownloadId(r.u32()?),
            received: r.u64()?,
            total: r.u64()?,
        },
        112 => EngineEvent::DownloadFinished {
            download: DownloadId(r.u32()?),
            ok: r.flag()?,
        },
        113..=115 => decode_page_event(kind, r)?,
        116..=120 | 123 => super::page_ui::decode_event(kind, r)?,
        121 => EngineEvent::Filter(Filter::from_code(r.u8()?).ok_or(DecodeError::BadValue)?),
        122 => decode_certificate(r)?,
        k => return Err(DecodeError::UnknownKind(k)),
    })
}

/// Kind 122: a certificate the engine does not take.
fn decode_certificate(r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    let (tab, faults) = (TabId(r.u32()?), r.u8()?);
    let mut moment = || i64::try_from(r.u64()?).map_err(|_| DecodeError::BadValue);
    let certificate = BadCertificate {
        faults,
        from: moment()?,
        until: moment()?,
    };
    Ok(EngineEvent::BadCertificate {
        tab,
        url: r.str()?,
        certificate,
    })
}

/// What a page does on its own: it asks for a tab, its process ends, a text field of it gets
/// or loses the keyboard.
fn decode_page_event(kind: u8, r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    let tab = TabId(r.u32()?);
    Ok(match kind {
        113 => EngineEvent::NewTab {
            opener: tab,
            url: r.str()?,
        },
        114 => EngineEvent::Crashed { tab },
        _ => {
            let (focused, kind) = (r.flag()?, r.u8()?);
            if kind >= crate::engine::TEXT_FIELD_KINDS {
                return Err(DecodeError::BadValue);
            }
            EngineEvent::TextField {
                tab,
                field: focused.then_some(kind),
            }
        }
    })
}

fn encode_engine(e: &EngineEvent) -> Writer {
    match e {
        EngineEvent::Navigated {
            tab,
            url,
            can_back,
            can_forward,
        } => Writer::new(102)
            .u32(tab.0)
            .u8(u8::from(*can_back))
            .u8(u8::from(*can_forward))
            .str(url),
        EngineEvent::Title { tab, title } => Writer::new(103).u32(tab.0).str(title),
        EngineEvent::Progress {
            tab,
            loading,
            progress,
        } => Writer::new(104)
            .u32(tab.0)
            .u8(u8::from(*loading))
            .f32(*progress),
        EngineEvent::Security { tab, secure } => Writer::new(105).u32(tab.0).u8(u8::from(*secure)),
        EngineEvent::Frame { tab, damage: d } => Writer::new(107)
            .u32(tab.0)
            .u32(d.x0)
            .u32(d.y0)
            .u32(d.x1)
            .u32(d.y1),
        EngineEvent::Permission {
            tab,
            request,
            host,
            kind,
        } => Writer::new(108)
            .u32(tab.0)
            .u32(request.0)
            .u8(kind.code())
            .str(host),
        EngineEvent::Blocked { tab, count } => Writer::new(109).u32(tab.0).u32(*count),
        EngineEvent::Filter(filter) => Writer::new(121).u8(filter.code()),
        EngineEvent::DownloadStarted {
            download,
            url,
            name,
        } => Writer::new(110).u32(download.0).str(url).str(name),
        EngineEvent::DownloadProgress {
            download,
            received,
            total,
        } => Writer::new(111).u32(download.0).u64(*received).u64(*total),
        EngineEvent::DownloadFinished { download, ok } => {
            Writer::new(112).u32(download.0).u8(u8::from(*ok))
        }
        page => encode_page_event(page),
    }
}

/// What a page does on its own (kinds 113–120 and 123): a new tab, its process ends, a text field,
/// its questions and its context menu, a form that is not sent; and that it did not come because
/// of its certificate (122).
fn encode_page_event(e: &EngineEvent) -> Writer {
    match e {
        EngineEvent::NewTab { opener, url } => Writer::new(113).u32(opener.0).str(url),
        EngineEvent::Crashed { tab } => Writer::new(114).u32(tab.0),
        EngineEvent::TextField { tab, field } => Writer::new(115)
            .u32(tab.0)
            .u8(u8::from(field.is_some()))
            .u8(field.unwrap_or(0)),
        EngineEvent::PageAsk { tab, request, ask } => {
            super::page_ui::encode_ask(*tab, *request, ask)
        }
        EngineEvent::PageContext(c) => super::page_ui::encode_context(c),
        EngineEvent::FormFault { tab, fault } => super::page_ui::encode_form(*tab, fault),
        EngineEvent::BadCertificate {
            tab,
            url,
            certificate: c,
        } => Writer::new(122)
            .u32(tab.0)
            .u8(c.faults)
            .u64(c.from.max(0).unsigned_abs())
            .u64(c.until.max(0).unsigned_abs())
            .str(url),
        EngineEvent::Copied { text } => super::page_ui::encode_copied(text),
        // every other event has its kind in `encode_engine`
        _ => Writer::new(0),
    }
}
