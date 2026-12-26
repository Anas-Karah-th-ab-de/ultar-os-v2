//! The operating trees of windows between the apps that tell them and the two readers
//! (`ultar_surface::proto::tree`; OFFEN-PLAN 5.2a, 1.5, 1.9).
//!
//! * The helper's look (right `ui.sight`): once, only what is visible on the screen – not
//!   scrolled away, not covered by another window – and never what its picture shows black
//!   (`capture_mask.rs`). The recording mark shows as for a picture.
//! * The screen reader (right `ui.screen-reader`): the surface that has the keys, whatever it
//!   is, and again after every change (`reader.rs`).
//!
//! The compositor keeps no tree: it checks each piece, cuts out what is not to be seen, says
//! whose tree it is and passes it on.

use super::reader::Reader;
use super::{ClientId, State, SurfaceKey};
use crate::geom::Rect;
use ultar_surface::proto::{
    ErrorCode, Event, LookAt, LookOutcome, OutputId, Rect as WireRect, Rights, Role, TreeChunk,
    TreeEnd, TreeEvent, TreeNode, TreeRequest, TreeStates, TreeSurface, TreeWindow, MAX_TREE_NODES,
};

/// How long an app has to tell its tree for a look.
pub const ANSWER_MS: u64 = 500;
/// Most surfaces one look asks.
const MAX_ASKED: usize = 8;
/// Most looks open at the same time.
const MAX_LOOKS: usize = 4;

/// What the compositor keeps about trees.
#[derive(Debug, Default)]
pub struct Trees {
    /// Trees asked for so far (their numbers).
    pub(super) count: u32,
    /// Asked for and not told to the end.
    pub(super) asked: Vec<Asked>,
    /// Looks not over yet.
    looks: Vec<Look>,
    /// The screen reader, while it reads.
    pub(super) reader: Option<Reader>,
    /// The key held down that went to the screen reader (its repeats go there too).
    pub(super) held: Option<u16>,
}

/// A tree asked for.
#[derive(Debug)]
pub(super) struct Asked {
    tree: u32,
    key: SurfaceKey,
    to: ClientId,
    /// The look it is for; 0: the screen reader.
    pub(super) ask: u32,
    /// What of it is passed on.
    scope: Scope,
    /// Void from then on.
    until: u64,
    /// Nodes told so far.
    nodes: usize,
}

/// What of a tree goes to whom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Scope {
    /// Everything (the screen reader).
    All,
    /// What is visible.
    Visible,
    /// What is at a point of the layout.
    At(i32, i32),
    /// What is visible in a rectangle of the layout.
    In(Rect),
}

#[derive(Debug)]
struct Look {
    to: ClientId,
    ask: u32,
    /// Some surface was told, or has no tree but may be seen.
    seen: bool,
}

impl State {
    /// One of the requests about trees.
    pub(super) fn tree_request(
        &mut self,
        client: ClientId,
        request: TreeRequest,
    ) -> Result<(), ErrorCode> {
        match request {
            TreeRequest::Tell => {
                if let Some(c) = self.clients.get_mut(&client) {
                    c.tells_trees = true;
                }
                Ok(())
            }
            TreeRequest::Nodes {
                surface,
                tree,
                nodes,
                end,
            } => {
                self.tree_told(SurfaceKey { client, surface }, tree, nodes, end);
                Ok(())
            }
            TreeRequest::Look { ask, at } => self.look(client, ask, at),
            TreeRequest::Watch { on, keys } => self.watch_trees(client, on, keys),
            TreeRequest::Act {
                tree,
                node,
                part,
                act,
            } => self.read_act(client, tree, (node, part), act),
        }
    }

    /// The helper looks: asks the surfaces it may see there.
    fn look(&mut self, client: ClientId, ask: u32, at: LookAt) -> Result<(), ErrorCode> {
        self.require(client, Rights::SIGHT)?;
        if self.session.trees.looks.len() >= MAX_LOOKS {
            return Err(ErrorCode::Limit);
        }
        let done = |outcome| Event::Tree(TreeEvent::Done { ask, outcome });
        let (keys, scope) = match self.looked_at(at) {
            Ok((keys, _)) if keys.is_empty() => {
                self.send(client, done(LookOutcome::Nothing));
                return Ok(());
            }
            Ok(found) => found,
            Err(outcome) => {
                self.send(client, done(outcome));
                return Ok(());
            }
        };
        self.session.recording_until = self.now + super::INDICATOR_MS;
        self.session.trees.looks.push(Look {
            to: client,
            ask,
            seen: false,
        });
        let until = self.now + ANSWER_MS;
        for key in keys.into_iter().take(MAX_ASKED) {
            self.ask_tree((key, client), (ask, scope), false, until);
        }
        self.end_looks();
        Ok(())
    }

    /// The surfaces a look is about, the frontmost first, and what of them; an error: how the
    /// look ends at once.
    fn looked_at(&self, at: LookAt) -> Result<(Vec<SurfaceKey>, Scope), LookOutcome> {
        if self.locked() {
            return Err(LookOutcome::Hidden);
        }
        let scene = self.scene();
        let point = match at {
            LookAt::Front => {
                if self.system_dialog().is_some() {
                    return Err(LookOutcome::Hidden);
                }
                let front = self.focus.ok_or(LookOutcome::Nothing)?;
                let placed = scene.iter().find(|p| p.key == front && p.window.is_some());
                let placed = placed.ok_or(LookOutcome::Nothing)?;
                if self.hidden_from_helper(placed) {
                    return Err(LookOutcome::Hidden);
                }
                return Ok((vec![front], Scope::Visible));
            }
            LookAt::Area { output, rect } => {
                let area = self.to_layout(output, rect).ok_or(LookOutcome::Nothing)?;
                let there = |p: &&super::Placed| p.content.intersect(&area).is_some();
                let found: Vec<_> = scene.iter().rev().filter(there).collect();
                let seen = found.iter().filter(|p| !self.hidden_from_helper(p));
                let keys: Vec<SurfaceKey> = seen.map(|p| p.key).collect();
                if keys.is_empty() && !found.is_empty() {
                    return Err(LookOutcome::Hidden);
                }
                return Ok((keys, Scope::In(area)));
            }
            LookAt::Pointer => (self.pointer.x as i32, self.pointer.y as i32),
            LookAt::Point { output, x, y } => {
                let (x, y) = (x.min(i32::MAX as u32), y.min(i32::MAX as u32));
                let pixel = WireRect::new(x as i32, y as i32, 1, 1);
                let r = self.to_layout(output, pixel).ok_or(LookOutcome::Nothing)?;
                (r.x, r.y)
            }
        };
        let top = scene.iter().rev().find(|p| {
            let frame = p.window.and_then(|i| self.windows.get(i)).map(|w| w.frame);
            frame.unwrap_or(p.content).contains(point.0, point.1)
        });
        match top {
            None => Err(LookOutcome::Nothing),
            Some(p) if self.hidden_from_helper(p) => Err(LookOutcome::Hidden),
            Some(p) => Ok((vec![p.key], Scope::At(point.0, point.1))),
        }
    }

    /// A rectangle in pixels of `output` in logical points of the layout.
    fn to_layout(&self, output: OutputId, r: WireRect) -> Option<Rect> {
        let o = self.layout.get(output)?;
        let point = |pixel: i64, up: bool| {
            let v = pixel as f64 / o.scale();
            (if up { v.ceil() } else { v.floor() }) as i32
        };
        let (x, y) = (point(r.x.into(), false), point(r.y.into(), false));
        let far = point(i64::from(r.x) + i64::from(r.width), true);
        let bottom = point(i64::from(r.y) + i64::from(r.height), true);
        let area = Rect::new(
            o.x.saturating_add(x),
            o.y.saturating_add(y),
            far - x,
            bottom - y,
        );
        area.intersect(&o.logical_rect())
    }

    /// Asks the client of a surface for its tree (`change`: when it differs from the last);
    /// one that tells none is passed on as [`TreeEnd::NoTree`] at once. `false`: that.
    pub(super) fn ask_tree(
        &mut self,
        (key, to): (SurfaceKey, ClientId),
        (ask, scope): (u32, Scope),
        change: bool,
        until: u64,
    ) -> bool {
        let trees = &mut self.session.trees;
        trees.count = trees.count.wrapping_add(1).max(1);
        let tree = trees.count;
        let asked = Asked {
            tree,
            key,
            to,
            ask,
            scope,
            until,
            nodes: 0,
        };
        if !self.clients.get(&key.client).is_some_and(|c| c.tells_trees) {
            self.pass_on(&asked, Vec::new(), TreeEnd::NoTree);
            return false;
        }
        if scope == Scope::All && !change {
            // The screen reader says at once where the keys went, before the app answers.
            self.pass_on(&asked, Vec::new(), TreeEnd::More);
        }
        self.session.trees.asked.push(asked);
        self.send(
            key.client,
            Event::Tree(TreeEvent::Wanted {
                surface: key.surface,
                tree,
                change,
            }),
        );
        true
    }

    /// An app told a piece of a tree: passed on if it was asked for, else nothing.
    fn tree_told(&mut self, key: SurfaceKey, tree: u32, nodes: Vec<TreeNode>, end: TreeEnd) {
        let trees = &mut self.session.trees;
        let Some(i) = (trees.asked.iter()).position(|a| a.tree == tree && a.key == key) else {
            return;
        };
        let mut asked = trees.asked.remove(i);
        asked.nodes += nodes.len();
        // An app that never comes to an end: its tree ends here.
        let end = if end == TreeEnd::More && asked.nodes >= MAX_TREE_NODES {
            TreeEnd::Last
        } else {
            end
        };
        self.pass_on(&asked, nodes, end);
        if end == TreeEnd::More {
            self.session.trees.asked.insert(i, asked);
        } else if asked.ask != 0 {
            self.end_looks();
        } else if let Some(reader) = &mut self.session.trees.reader {
            reader.told(self.now, end);
        }
    }

    /// Sends a piece of a tree to who asked for it, without what is not to be seen.
    fn pass_on(&mut self, asked: &Asked, nodes: Vec<TreeNode>, end: TreeEnd) {
        let nodes: Vec<TreeNode> = if asked.scope == Scope::All {
            nodes.into_iter().map(TreeNode::without_secret).collect()
        } else {
            // What may be seen is asked now: a password field may have opened meanwhile.
            let scene = self.scene();
            let at = scene.iter().position(|p| p.key == asked.key);
            let Some(at) = at.filter(|&at| !self.hidden_from_helper(&scene[at])) else {
                return;
            };
            let covers: Vec<Rect> = (scene[at + 1..].iter())
                .map(|p| match p.window.and_then(|i| self.windows.get(i)) {
                    Some(w) => w.frame,
                    None => p.content,
                })
                .collect();
            let place = (self.whole(&scene[at]), scene[at].content);
            let seen = |n: &TreeNode| visible(n, place, asked.scope, &covers);
            nodes
                .into_iter()
                .filter(seen)
                .map(TreeNode::without_secret)
                .collect()
        };
        let Some(window) = self.tree_window(asked.key) else {
            return;
        };
        let look = |l: &&mut Look| l.to == asked.to && l.ask == asked.ask;
        if let Some(look) = self.session.trees.looks.iter_mut().find(look) {
            look.seen = true;
        }
        self.send(
            asked.to,
            Event::Tree(TreeEvent::Chunk(Box::new(TreeChunk {
                ask: asked.ask,
                tree: asked.tree,
                window,
                nodes,
                end,
            }))),
        );
    }

    /// Whose tree it is, as the compositor knows it.
    fn tree_window(&self, key: SurfaceKey) -> Option<TreeWindow> {
        let surface = self.surface(key)?;
        let window = self.window_index(key).map(|i| &self.windows[i]);
        let area = match window {
            Some(w) => w.content(),
            None => self.layer_whole(key)?,
        };
        let output = self.window_output(area)?;
        let kind = match surface.role {
            Role::Toplevel => TreeSurface::Window,
            Role::Popup { parent, .. } => {
                let parent = SurfaceKey {
                    surface: parent,
                    ..key
                };
                match self.surface(parent).map(|s| s.role) {
                    Some(Role::Panel { .. }) => TreeSurface::Sheet,
                    _ => TreeSurface::Window,
                }
            }
            Role::Panel { .. } => TreeSurface::Panel,
            Role::SystemDialog => TreeSurface::Dialog,
            Role::Lock => TreeSurface::Lock,
            Role::CallScreen => TreeSurface::Call,
            Role::InputPanel => TreeSurface::Keyboard,
            Role::Background => TreeSurface::Desktop,
            Role::Overlay => TreeSurface::Notice,
        };
        Some(TreeWindow {
            window: window.map_or(0, |w| w.id),
            kind,
            app_id: self.clients.get(&key.client)?.app_id.clone(),
            title: surface.title.clone(),
            area: WireRect::new(area.x, area.y, area.w.max(0) as u32, area.h.max(0) as u32),
            output,
            scale_milli: self
                .layout
                .get(output)
                .map_or(1000, |o| (o.scale() * 1000.0).round() as u32),
        })
    }

    /// Ends every look nothing is waited for any more.
    fn end_looks(&mut self) {
        let trees = &mut self.session.trees;
        let asked = &trees.asked;
        let open = |l: &Look| asked.iter().any(|a| a.to == l.to && a.ask == l.ask);
        let (open, over): (Vec<Look>, Vec<Look>) = trees.looks.drain(..).partition(open);
        trees.looks = open;
        for look in over {
            let outcome = if look.seen {
                LookOutcome::Seen
            } else {
                LookOutcome::Hidden
            };
            let ask = look.ask;
            self.send(look.to, Event::Tree(TreeEvent::Done { ask, outcome }));
        }
    }

    /// Ends what waited too long and keeps the screen reader at the surface with the keys.
    pub fn tick_trees(&mut self) {
        let now = self.now;
        let trees = &mut self.session.trees;
        if trees.asked.iter().any(|a| a.until <= now) {
            let (late, open): (Vec<Asked>, Vec<Asked>) =
                trees.asked.drain(..).partition(|a| a.until <= now);
            trees.asked = open;
            for asked in late {
                self.pass_on(&asked, Vec::new(), TreeEnd::NoTree);
            }
            self.end_looks();
        }
        self.follow_keys();
    }

    /// When a look gives up or the screen reader's next tree is due.
    pub(super) fn trees_deadline(&self) -> Option<u64> {
        let trees = &self.session.trees;
        let until = trees
            .asked
            .iter()
            .map(|a| a.until)
            .filter(|&u| u < u64::MAX);
        let waits = trees.asked.iter().any(|a| a.ask == 0);
        let next = trees.reader.as_ref().filter(|_| !waits);
        let next = next.and_then(Reader::due);
        until.chain(next).min()
    }

    /// A client is gone: what it asked for and what was asked of it.
    pub(super) fn trees_forget(&mut self, client: ClientId) {
        let trees = &mut self.session.trees;
        trees
            .asked
            .retain(|a| a.to != client && a.key.client != client);
        trees.looks.retain(|l| l.to != client);
        if trees.reader.as_ref().is_some_and(|r| r.client == client) {
            trees.reader = None;
        }
        self.end_looks();
    }
}

/// `node` of a surface whose content goes to `whole` and is seen in `content` can be seen on the
/// screen: in view, inside the content, in the scope, and its middle not under one of `covers`.
fn visible(node: &TreeNode, (whole, content): (Rect, Rect), scope: Scope, covers: &[Rect]) -> bool {
    if node.states.has(TreeStates::OFFSCREEN) {
        return false;
    }
    let r = node.rect;
    let side = |v: u32| v.min(1 << 20) as i32;
    let place = Rect::new(
        whole.x.saturating_add(r.x),
        whole.y.saturating_add(r.y),
        side(r.width),
        side(r.height),
    );
    let shown = match scope {
        Scope::In(area) => place.intersect(&content).and_then(|p| p.intersect(&area)),
        _ => place.intersect(&content),
    };
    let Some(shown) = shown else {
        return false;
    };
    if let Scope::At(x, y) = scope {
        // The surface is the topmost there: only the point counts.
        return shown.contains(x, y);
    }
    let (x, y) = (shown.x + shown.w / 2, shown.y + shown.h / 2);
    !covers.iter().any(|c| c.contains(x, y))
}
