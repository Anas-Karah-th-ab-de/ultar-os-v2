//! The bytes of the requests and events about trees ([`super::tree`]).

use super::tree::*;
use super::tree_roles::{TreeRole, TreeStates};
use super::types::{Modifiers, OutputId, Rect, SurfaceId, MAX_APP_ID, MAX_TITLE};
use crate::wire::{Reader, WireError, Writer};

/// First opcode of the requests: a piece of a tree, a look, watching, operating, "I tell
/// trees".
pub const FIRST_REQUEST: u16 = 72;
/// Last opcode of the requests.
pub const LAST_REQUEST: u16 = 76;
/// First opcode of the events: tree wanted, a piece of a tree, a look is over, operate, a key.
pub const FIRST_EVENT: u16 = 50;
/// Last opcode of the events.
pub const LAST_EVENT: u16 = 54;

const PART: u8 = 1;
const CARET: u8 = 2;

impl TreeRequest {
    /// Opcode on the wire.
    pub(super) fn opcode(&self) -> u16 {
        match self {
            TreeRequest::Nodes { .. } => 72,
            TreeRequest::Look { .. } => 73,
            TreeRequest::Watch { .. } => 74,
            TreeRequest::Act { .. } => 75,
            TreeRequest::Tell => 76,
        }
    }

    pub(super) fn encode(&self, w: &mut Writer) {
        match self {
            TreeRequest::Nodes {
                surface,
                tree,
                nodes,
                end,
            } => {
                w.u32(surface.0).u32(*tree).u8(end_code(*end));
                encode_nodes(nodes, w);
            }
            TreeRequest::Look { ask, at } => {
                w.u32(*ask);
                encode_at(at, w);
            }
            TreeRequest::Watch { on, keys } => {
                w.bool(*on).u8(keys.0);
            }
            TreeRequest::Act {
                tree,
                node,
                part,
                act,
            } => {
                w.u32(*tree);
                encode_target(*node, *part, *act, w);
            }
            TreeRequest::Tell => {}
        }
    }

    pub(super) fn decode(opcode: u16, r: &mut Reader<'_>) -> Result<TreeRequest, WireError> {
        Ok(match opcode {
            72 => TreeRequest::Nodes {
                surface: SurfaceId(r.u32()?),
                tree: r.u32()?,
                end: decode_end(r)?,
                nodes: decode_nodes(r)?,
            },
            73 => TreeRequest::Look {
                ask: match r.u32()? {
                    0 => return Err(WireError::BadValue),
                    ask => ask,
                },
                at: decode_at(r)?,
            },
            74 => TreeRequest::Watch {
                on: r.bool()?,
                keys: Modifiers(r.u8()?),
            },
            75 => {
                let tree = r.u32()?;
                let (node, part, act) = decode_target(r)?;
                TreeRequest::Act {
                    tree,
                    node,
                    part,
                    act,
                }
            }
            76 => TreeRequest::Tell,
            _ => return Err(WireError::BadValue),
        })
    }
}

impl TreeEvent {
    /// Opcode on the wire.
    pub(super) fn opcode(&self) -> u16 {
        match self {
            TreeEvent::Wanted { .. } => 50,
            TreeEvent::Chunk(_) => 51,
            TreeEvent::Done { .. } => 52,
            TreeEvent::Act { .. } => 53,
            TreeEvent::Key { .. } => 54,
        }
    }

    pub(super) fn encode(&self, w: &mut Writer) {
        match self {
            TreeEvent::Wanted {
                surface,
                tree,
                change,
            } => {
                w.u32(surface.0).u32(*tree).bool(*change);
            }
            TreeEvent::Chunk(chunk) => {
                w.u32(chunk.ask).u32(chunk.tree).u8(end_code(chunk.end));
                encode_window(&chunk.window, w);
                encode_nodes(&chunk.nodes, w);
            }
            TreeEvent::Done { ask, outcome } => {
                w.u32(*ask).u8(match outcome {
                    LookOutcome::Seen => 0,
                    LookOutcome::Hidden => 1,
                    LookOutcome::Nothing => 2,
                });
            }
            TreeEvent::Act {
                surface,
                node,
                part,
                act,
                serial,
            } => {
                w.u32(surface.0).u32(*serial);
                encode_target(*node, *part, *act, w);
            }
            TreeEvent::Key {
                code,
                modifiers,
                serial,
            } => {
                w.u16(*code).u8(modifiers.0).u32(*serial);
            }
        }
    }

    pub(super) fn decode(opcode: u16, r: &mut Reader<'_>) -> Result<TreeEvent, WireError> {
        Ok(match opcode {
            50 => TreeEvent::Wanted {
                surface: SurfaceId(r.u32()?),
                tree: r.u32()?,
                change: r.bool()?,
            },
            51 => {
                let (ask, tree, end) = (r.u32()?, r.u32()?, decode_end(r)?);
                TreeEvent::Chunk(Box::new(TreeChunk {
                    ask,
                    tree,
                    window: decode_window(r)?,
                    nodes: decode_nodes(r)?,
                    end,
                }))
            }
            52 => TreeEvent::Done {
                ask: r.u32()?,
                outcome: match r.u8()? {
                    0 => LookOutcome::Seen,
                    1 => LookOutcome::Hidden,
                    2 => LookOutcome::Nothing,
                    _ => return Err(WireError::BadValue),
                },
            },
            53 => {
                let (surface, serial) = (SurfaceId(r.u32()?), r.u32()?);
                let (node, part, act) = decode_target(r)?;
                TreeEvent::Act {
                    surface,
                    node,
                    part,
                    act,
                    serial,
                }
            }
            54 => TreeEvent::Key {
                code: r.u16()?,
                modifiers: Modifiers(r.u8()?),
                serial: r.u32()?,
            },
            _ => return Err(WireError::BadValue),
        })
    }
}

fn end_code(end: TreeEnd) -> u8 {
    match end {
        TreeEnd::More => 0,
        TreeEnd::Last => 1,
        TreeEnd::NoTree => 2,
    }
}

fn decode_end(r: &mut Reader<'_>) -> Result<TreeEnd, WireError> {
    Ok(match r.u8()? {
        0 => TreeEnd::More,
        1 => TreeEnd::Last,
        2 => TreeEnd::NoTree,
        _ => return Err(WireError::BadValue),
    })
}

fn encode_at(at: &LookAt, w: &mut Writer) {
    match at {
        LookAt::Front => {
            w.u8(0);
        }
        LookAt::Pointer => {
            w.u8(1);
        }
        LookAt::Point { output, x, y } => {
            w.u8(2).u32(output.0).u32(*x).u32(*y);
        }
        LookAt::Area { output, rect } => {
            w.u8(3).u32(output.0);
            rect.encode(w);
        }
    }
}

fn decode_at(r: &mut Reader<'_>) -> Result<LookAt, WireError> {
    Ok(match r.u8()? {
        0 => LookAt::Front,
        1 => LookAt::Pointer,
        2 => LookAt::Point {
            output: OutputId(r.u32()?),
            x: r.u32()?,
            y: r.u32()?,
        },
        3 => LookAt::Area {
            output: OutputId(r.u32()?),
            rect: Rect::decode(r)?,
        },
        _ => return Err(WireError::BadValue),
    })
}

fn encode_target(node: u64, part: Option<u32>, act: TreeAction, w: &mut Writer) {
    w.u64(node).bool(part.is_some());
    if let Some(part) = part {
        w.u32(part);
    }
    w.u8(match act {
        TreeAction::Focus => 0,
        TreeAction::Press => 1,
        TreeAction::Show => 2,
    });
}

fn decode_target(r: &mut Reader<'_>) -> Result<(u64, Option<u32>, TreeAction), WireError> {
    let node = r.u64()?;
    let part = if r.bool()? { Some(r.u32()?) } else { None };
    let act = match r.u8()? {
        0 => TreeAction::Focus,
        1 => TreeAction::Press,
        2 => TreeAction::Show,
        _ => return Err(WireError::BadValue),
    };
    Ok((node, part, act))
}

fn encode_window(window: &TreeWindow, w: &mut Writer) {
    let kind = TreeSurface::ALL.iter().position(|k| *k == window.kind);
    w.u32(window.window)
        .u8(kind.unwrap_or(0) as u8)
        .str(&window.app_id, MAX_APP_ID)
        .str(&window.title, MAX_TITLE);
    window.area.encode(w);
    w.u32(window.output.0).u32(window.scale_milli);
}

fn decode_window(r: &mut Reader<'_>) -> Result<TreeWindow, WireError> {
    Ok(TreeWindow {
        window: r.u32()?,
        kind: *TreeSurface::ALL
            .get(usize::from(r.u8()?))
            .ok_or(WireError::BadValue)?,
        app_id: r.str(MAX_APP_ID)?,
        title: r.str(MAX_TITLE)?,
        area: Rect::decode(r)?,
        output: OutputId(r.u32()?),
        scale_milli: r.u32()?,
    })
}

fn encode_nodes(nodes: &[TreeNode], w: &mut Writer) {
    let nodes = &nodes[..nodes.len().min(MAX_TREE_PART)];
    w.u16(nodes.len() as u16);
    nodes.iter().for_each(|n| encode_node(n, w));
}

fn decode_nodes(r: &mut Reader<'_>) -> Result<Vec<TreeNode>, WireError> {
    let n = usize::from(r.u16()?);
    if n > MAX_TREE_PART {
        return Err(WireError::TooLong);
    }
    (0..n).map(|_| decode_node(r)).collect()
}

/// Text of an app without the characters a decoder refuses: a control character becomes a
/// space, line breaks and tabs stay.
fn plain(text: &str) -> std::borrow::Cow<'_, str> {
    let bad = |c: char| c.is_control() && c != '\n' && c != '\t';
    if text.contains(bad) {
        text.replace(bad, " ").into()
    } else {
        text.into()
    }
}

fn encode_node(n: &TreeNode, w: &mut Writer) {
    // Whoever writes it: the content of a password field never gets onto the wire.
    let secret = n.role == TreeRole::PasswordField;
    let caret = n.caret.filter(|_| !secret);
    let has = |on: bool, bit: u8| if on { bit } else { 0 };
    w.u64(n.node)
        .u8(has(n.part.is_some(), PART) | has(caret.is_some(), CARET));
    if let Some(part) = n.part {
        w.u32(part);
    }
    let role = TreeRole::ALL.iter().position(|r| *r == n.role);
    w.u8(role.unwrap_or(0) as u8)
        .u32(n.states.0 & TreeStates::KNOWN);
    n.rect.encode(w);
    let value = if secret { "" } else { n.value.as_str() };
    w.str(&plain(&n.name), MAX_TREE_TEXT)
        .str(&plain(value), MAX_TREE_VALUE)
        .str(&plain(&n.description), MAX_TREE_TEXT)
        .str(&plain(&n.error), MAX_TREE_TEXT)
        .str(&plain(&n.label), MAX_TREE_TEXT)
        .u8(n.level)
        .u32(n.position.0)
        .u32(n.position.1);
    if let Some((start, end)) = caret {
        w.u32(start).u32(end);
    }
}

fn decode_node(r: &mut Reader<'_>) -> Result<TreeNode, WireError> {
    let (node, flags) = (r.u64()?, r.u8()?);
    if flags & !(PART | CARET) != 0 {
        return Err(WireError::BadValue);
    }
    let part = if flags & PART != 0 {
        Some(r.u32()?)
    } else {
        None
    };
    let role = *TreeRole::ALL
        .get(usize::from(r.u8()?))
        .ok_or(WireError::BadValue)?;
    let states = TreeStates(r.u32()?);
    if states.0 & !TreeStates::KNOWN != 0 {
        return Err(WireError::BadValue);
    }
    let mut out = TreeNode::new(node, role, Rect::decode(r)?);
    out.part = part;
    out.states = states;
    out.name = r.text(MAX_TREE_TEXT)?;
    out.value = r.text(MAX_TREE_VALUE)?;
    out.description = r.text(MAX_TREE_TEXT)?;
    out.error = r.text(MAX_TREE_TEXT)?;
    out.label = r.text(MAX_TREE_TEXT)?;
    out.level = r.u8()?;
    out.position = (r.u32()?, r.u32()?);
    if flags & CARET != 0 {
        out.caret = Some((r.u32()?, r.u32()?));
    }
    Ok(out.without_secret())
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
