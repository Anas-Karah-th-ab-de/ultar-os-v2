//! The page's questions on the wire (OFFEN-PLAN 2.10b): events 116 (dialog), 117 (`<select>`),
//! 118 (file field), 119 (context menu), 120 (what a page copied), 123 (a form that is not sent)
//! and commands 17 (the answer), 18 (an editing command) and 19 (a download, `messages.rs`).
//! Every list and text is bounded; a host that sends more is refused like any other violation.

use super::{DecodeError, Reader, Writer};
use crate::engine::page_ui::{
    cut, DialogKind, EditCommand, FormFault, FormKind, PageAnswer, PageAsk, PageContext,
    PageOption, MAX_ACCEPT, MAX_COPIED, MAX_DIALOG_TEXT, MAX_FILES, MAX_FORM_TEXT, MAX_OPTIONS,
    MAX_OPTION_LABEL,
};
use crate::engine::{EngineEvent, RequestId, TabId};

/// The event of a page's question.
pub(super) fn encode_ask(tab: TabId, request: RequestId, ask: &PageAsk) -> Writer {
    match ask {
        PageAsk::Dialog {
            kind,
            message,
            default,
        } => Writer::new(116)
            .u32(tab.0)
            .u32(request.0)
            .u8(kind.code())
            .str(&cut(message, MAX_DIALOG_TEXT))
            .str(&cut(default, MAX_DIALOG_TEXT)),
        PageAsk::Choose { options, x, y } => {
            let shown = &options[..options.len().min(MAX_OPTIONS)];
            let mut w = Writer::new(117)
                .u32(tab.0)
                .u32(request.0)
                .f32(*x)
                .f32(*y)
                .u16(shown.len() as u16);
            for o in shown {
                let flags =
                    u8::from(o.enabled) | u8::from(o.selected) << 1 | u8::from(o.group) << 2;
                w = w.u8(flags).str(&cut(&o.label, MAX_OPTION_LABEL));
            }
            w
        }
        PageAsk::Files { multiple, accept } => {
            let shown = &accept[..accept.len().min(MAX_ACCEPT)];
            let mut w = Writer::new(118)
                .u32(tab.0)
                .u32(request.0)
                .u8(u8::from(*multiple))
                .u8(shown.len() as u8);
            for a in shown {
                w = w.str(&cut(a, 128));
            }
            w
        }
    }
}

/// The event of a context menu.
pub(super) fn encode_context(c: &PageContext) -> Writer {
    let flags = u8::from(c.editable) | u8::from(c.selection) << 1;
    Writer::new(119)
        .u32(c.tab.0)
        .u32(c.x)
        .u32(c.y)
        .u8(flags)
        .str(c.link.as_deref().unwrap_or(""))
        .str(c.image.as_deref().unwrap_or(""))
}

/// The event of what a page copied.
pub(super) fn encode_copied(text: &str) -> Writer {
    Writer::new(120).long_str(text, MAX_COPIED)
}

/// The event of a form that is not sent.
pub(super) fn encode_form(tab: TabId, fault: &FormFault) -> Writer {
    Writer::new(123)
        .u32(tab.0)
        .u8(fault.kind.code())
        .str(&cut(&fault.detail, MAX_FORM_TEXT))
}

fn decode_form(tab: TabId, r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    let kind = FormKind::from_code(r.u8()?).ok_or(DecodeError::BadValue)?;
    let detail = r.str()?;
    if detail.len() > MAX_FORM_TEXT {
        return Err(DecodeError::TooLong);
    }
    let fault = FormFault { kind, detail };
    Ok(EngineEvent::FormFault { tab, fault })
}

/// Events 116–120 and 123.
pub(super) fn decode_event(kind: u8, r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    if kind == 120 {
        let text = r.long_str(MAX_COPIED)?;
        return Ok(EngineEvent::Copied { text });
    }
    let tab = TabId(r.u32()?);
    match kind {
        119 => return decode_context(tab, r),
        123 => return decode_form(tab, r),
        _ => {}
    }
    let request = RequestId(r.u32()?);
    let ask = match kind {
        116 => decode_dialog(r)?,
        117 => decode_choose(r)?,
        _ => {
            let (multiple, n) = (r.flag()?, usize::from(r.u8()?));
            if n > MAX_ACCEPT {
                return Err(DecodeError::BadValue);
            }
            let accept = (0..n).map(|_| r.str()).collect::<Result<Vec<_>, _>>()?;
            PageAsk::Files { multiple, accept }
        }
    };
    Ok(EngineEvent::PageAsk { tab, request, ask })
}

fn decode_context(tab: TabId, r: &mut Reader<'_>) -> Result<EngineEvent, DecodeError> {
    let (x, y, flags) = (r.u32()?, r.u32()?, r.u8()?);
    if flags > 3 {
        return Err(DecodeError::BadValue);
    }
    let some = |s: String| (!s.is_empty()).then_some(s);
    Ok(EngineEvent::PageContext(PageContext {
        tab,
        x,
        y,
        editable: flags & 1 != 0,
        selection: flags & 2 != 0,
        link: some(r.str()?),
        image: some(r.str()?),
    }))
}

fn decode_dialog(r: &mut Reader<'_>) -> Result<PageAsk, DecodeError> {
    let kind = DialogKind::from_code(r.u8()?).ok_or(DecodeError::BadValue)?;
    let (message, default) = (r.str()?, r.str()?);
    if message.len() > MAX_DIALOG_TEXT || default.len() > MAX_DIALOG_TEXT {
        return Err(DecodeError::TooLong);
    }
    Ok(PageAsk::Dialog {
        kind,
        message,
        default,
    })
}

fn decode_choose(r: &mut Reader<'_>) -> Result<PageAsk, DecodeError> {
    let (x, y, n) = (r.f32()?, r.f32()?, usize::from(r.u16()?));
    if n > MAX_OPTIONS {
        return Err(DecodeError::BadValue);
    }
    let mut options = Vec::with_capacity(n);
    for _ in 0..n {
        let flags = r.u8()?;
        if flags > 7 {
            return Err(DecodeError::BadValue);
        }
        let label = r.str()?;
        if label.len() > MAX_OPTION_LABEL {
            return Err(DecodeError::TooLong);
        }
        options.push(PageOption {
            label,
            enabled: flags & 1 != 0,
            selected: flags & 2 != 0,
            group: flags & 4 != 0,
        });
    }
    Ok(PageAsk::Choose { options, x, y })
}

/// Command 17: the answer to a page's question.
pub(super) fn encode_answer(request: RequestId, answer: &PageAnswer) -> Writer {
    let w = Writer::new(17).u32(request.0);
    match answer {
        PageAnswer::Dialog { ok, text } => {
            w.u8(0).u8(u8::from(*ok)).str(&cut(text, MAX_DIALOG_TEXT))
        }
        PageAnswer::Choose(index) => w.u8(1).u32(index.map_or(u32::MAX, |i| i)),
        PageAnswer::Files(paths) => {
            let shown = &paths[..paths.len().min(MAX_FILES)];
            let mut w = w.u8(2).u8(shown.len() as u8);
            for p in shown {
                w = w.str(p);
            }
            w
        }
    }
}

/// Command 17 read back.
pub(super) fn decode_answer(r: &mut Reader<'_>) -> Result<(RequestId, PageAnswer), DecodeError> {
    let request = RequestId(r.u32()?);
    let answer = match r.u8()? {
        0 => {
            let ok = r.flag()?;
            let text = r.str()?;
            if text.len() > MAX_DIALOG_TEXT {
                return Err(DecodeError::TooLong);
            }
            PageAnswer::Dialog { ok, text }
        }
        1 => PageAnswer::Choose(Some(r.u32()?).filter(|i| *i != u32::MAX)),
        2 => {
            let n = usize::from(r.u8()?);
            if n > MAX_FILES {
                return Err(DecodeError::BadValue);
            }
            PageAnswer::Files((0..n).map(|_| r.str()).collect::<Result<_, _>>()?)
        }
        _ => return Err(DecodeError::BadValue),
    };
    Ok((request, answer))
}

/// Command 18: an editing command.
pub(super) fn encode_edit(tab: TabId, command: EditCommand) -> Writer {
    Writer::new(18).u32(tab.0).u8(command.code())
}

/// Command 18 read back.
pub(super) fn decode_edit(r: &mut Reader<'_>) -> Result<(TabId, EditCommand), DecodeError> {
    let tab = TabId(r.u32()?);
    let command = EditCommand::from_code(r.u8()?).ok_or(DecodeError::BadValue)?;
    Ok((tab, command))
}
