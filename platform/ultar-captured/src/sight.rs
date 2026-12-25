//! What the helper sees as texts and controls (`capture.tree`, `.at`, `.region`): the operating
//! trees the apps tell through the compositor (`ultar_surface::proto::tree`), and for a window
//! without one its picture, read by the text recognition.

use crate::grab::{grab_masked, jpeg_within, Frame};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::capture_sight::{
    Kind, Node, Part, SeenOutcome, Source, Window, MAX_NODES, MAX_TEXT,
};
use ultar_bus::messages::ocr::{Coding, Read, TextLine, MAX_PICTURE};
use ultar_surface::client::Client;
use ultar_surface::proto::{
    Event, LookAt, LookOutcome, OutputId, OutputInfo, Rect, Request, TreeAssembly, TreeEvent,
    TreeNode, TreeRequest, TreeRole, TreeStates, TreeSurface, WholeTree,
};

/// Longest time for a look: the compositor gives an app half a second.
const DEADLINE: Duration = Duration::from_secs(3);
/// How long the compositor may take to name its outputs after the connection.
const OUTPUTS: Duration = Duration::from_millis(500);

/// Where to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// The window the person works in.
    Front,
    /// Output and pixel; `None`: under the pointer.
    Point(Option<(u32, u32, u32)>),
    /// A part of an output (`None`: the primary one).
    Part(Option<u32>, Part),
}

/// What the compositor told: the trees, the frontmost first, and its outputs.
#[derive(Debug)]
pub struct Told {
    /// The trees.
    pub trees: Vec<WholeTree>,
    /// The outputs (places are pixels of one).
    pub outputs: Vec<OutputInfo>,
    /// The part looked at, in pixels of its output.
    pub area: Option<(OutputId, Rect)>,
}

/// Asks the compositor at `socket` for the operating trees `at` a place.
pub fn look(socket: &Path, at: Where) -> Result<Told, SeenOutcome> {
    let failed = |_| SeenOutcome::Failed;
    let mut client =
        Client::connect(socket, "ultar-captured").map_err(|_| SeenOutcome::NoDisplay)?;
    let area = match at {
        Where::Part(output, part) => {
            let output = output_of(&mut client, output)?;
            let (x, y, w, h) = part
                .pixels(output.width, output.height)
                .ok_or(SeenOutcome::Nothing)?;
            Some((output.id, Rect::new(x as i32, y as i32, w, h)))
        }
        _ => None,
    };
    let at = match (at, area) {
        (_, Some((output, rect))) => LookAt::Area { output, rect },
        (Where::Point(Some((output, x, y))), _) => LookAt::Point {
            output: OutputId(output),
            x,
            y,
        },
        (Where::Point(None), _) => LookAt::Pointer,
        _ => LookAt::Front,
    };
    let ask = Request::Tree(TreeRequest::Look { ask: 1, at });
    client.send(&ask).map_err(failed)?;
    let (start, mut assembly) = (Instant::now(), TreeAssembly::default());
    let mut trees = Vec::new();
    loop {
        let remaining = DEADLINE.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(SeenOutcome::Failed);
        }
        match client.next_event(Some(remaining)).map_err(failed)? {
            Some(Event::Tree(TreeEvent::Chunk(chunk))) => trees.extend(assembly.take(*chunk)),
            Some(Event::Tree(TreeEvent::Done { outcome, .. })) => {
                let outputs = client.outputs().to_vec();
                return match outcome {
                    LookOutcome::Seen => Ok(Told {
                        trees,
                        outputs,
                        area,
                    }),
                    LookOutcome::Hidden => Err(SeenOutcome::Hidden),
                    LookOutcome::Nothing => Err(SeenOutcome::Nothing),
                };
            }
            _ => {}
        }
    }
}

/// The output `wanted`, or the primary one.
fn output_of(client: &mut Client, wanted: Option<u32>) -> Result<OutputInfo, SeenOutcome> {
    let start = Instant::now();
    loop {
        let known = client.outputs().iter();
        let found = known.clone().find(|o| match wanted {
            Some(id) => o.id.0 == id,
            None => o.primary,
        });
        if let Some(output) = found {
            return Ok(output.clone());
        }
        let remaining = OUTPUTS.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(SeenOutcome::NoDisplay);
        }
        client
            .next_event(Some(remaining))
            .map_err(|_| SeenOutcome::Failed)?;
    }
}

/// Smallest side in pixels from which a picture inside a window is worth reading.
const PICTURE: (u32, u32) = (200, 100);
/// Most pictures read for one look.
const MAX_PICTURES: usize = 3;

/// Reads the text in pictures of the screen, each output taken once.
struct Pictures<'a, R> {
    socket: &'a Path,
    /// The recognition; `None`: this device cannot read.
    read: R,
    frames: Vec<(OutputId, Option<Frame>)>,
    /// How many more may be read.
    remaining: usize,
}

impl<R: Fn(Read) -> Option<Vec<TextLine>>> Pictures<'_, R> {
    /// The lines of text in `cut` of `output`, as nodes in the screen's pixels.
    fn lines(&mut self, output: OutputId, cut: Rect) -> Option<Vec<Node>> {
        self.remaining = self.remaining.checked_sub(1)?;
        let at = self.frames.iter().position(|(id, _)| *id == output);
        let at = at.unwrap_or_else(|| {
            let frame = grab_masked(self.socket, Some(output.0)).ok();
            self.frames.push((output, frame));
            self.frames.len() - 1
        });
        read_lines(self.frames.get(at)?.1.as_ref()?, cut, &self.read)
    }
}

/// The windows of `told` for the helper; `read` reads the lines of a picture (`None`: this
/// device cannot): of a window without a tree, and of the larger pictures inside the others (a
/// web page, a photo, a scanned page).
pub fn windows(
    socket: &Path,
    told: Told,
    read: impl Fn(Read) -> Option<Vec<TextLine>>,
) -> Vec<Window> {
    let mut room = (MAX_NODES, MAX_TEXT);
    let mut pictures = Pictures {
        socket,
        read,
        frames: Vec::new(),
        remaining: MAX_PICTURES,
    };
    let mut out = Vec::new();
    for tree in &told.trees {
        let Some(kind) = kind(tree.window.kind) else {
            continue;
        };
        let output = told.outputs.iter().find(|o| o.id == tree.window.output);
        // the window's own place, or the part of it that was asked for
        let shown = output.and_then(|output| {
            let place = to_pixels(tree.window.area, output, tree.window.scale_milli);
            match told.area.filter(|(o, _)| *o == output.id) {
                Some((_, area)) => intersect(place, area),
                None => Some(place),
            }
        });
        let (source, nodes) = if tree.told {
            let mut nodes = Vec::new();
            for node in tree.nodes.iter().filter_map(|n| node(n, tree, output)) {
                let picture = picture_of(&node).and_then(|p| intersect(p, shown?));
                nodes.push(node);
                let lines = picture.and_then(|p| pictures.lines(tree.window.output, p));
                nodes.extend(lines.unwrap_or_default());
            }
            (Source::Told, nodes)
        } else if kind == Kind::Window {
            match shown.and_then(|cut| pictures.lines(tree.window.output, cut)) {
                Some(lines) => (Source::Read, lines),
                None => (Source::Unread, Vec::new()),
            }
        } else {
            continue;
        };
        out.push(Window {
            kind,
            app: tree.window.app_id.clone(),
            title: tree.window.title.clone(),
            source,
            nodes: fitting(nodes, &mut room),
        });
    }
    out
}

/// Where a node is that shows a picture of some size.
fn picture_of(node: &Node) -> Option<Rect> {
    let (x, y, w, h) = node.place;
    let large = w >= PICTURE.0 && h >= PICTURE.1;
    (node.role == TreeRole::Image.word() && large).then(|| Rect::new(x, y, w, h))
}

/// The kinds of surfaces the helper hears of (the compositor tells it no others).
fn kind(surface: TreeSurface) -> Option<Kind> {
    match surface {
        TreeSurface::Window => Some(Kind::Window),
        TreeSurface::Panel => Some(Kind::Bar),
        TreeSurface::Desktop => Some(Kind::Desktop),
        _ => None,
    }
}

/// The nodes there is room for.
fn fitting(nodes: Vec<Node>, (count, bytes): &mut (usize, usize)) -> Vec<Node> {
    let mut out = Vec::new();
    for node in nodes {
        let size = node.name.len() + node.value.len() + node.label.len() + node.note.len();
        if *count == 0 || size > *bytes {
            break;
        }
        *count -= 1;
        *bytes -= size;
        out.push(node);
    }
    out
}

/// A node of a told tree with its place in pixels; `None`: it says nothing (a group, a
/// nameless picture).
fn node(n: &TreeNode, tree: &WholeTree, output: Option<&OutputInfo>) -> Option<Node> {
    let note = if n.error.is_empty() {
        &n.description
    } else {
        &n.error
    };
    let own = [&n.name, &n.value, note];
    if own.iter().all(|t| t.trim().is_empty()) && n.role != TreeRole::PasswordField {
        return None;
    }
    let area = tree.window.area;
    let at = Rect::new(
        area.x.saturating_add(n.rect.x),
        area.y.saturating_add(n.rect.y),
        n.rect.width,
        n.rect.height,
    );
    let place = output.map_or(at, |o| to_pixels(at, o, tree.window.scale_milli));
    Some(Node {
        role: n.role.word().to_owned(),
        name: n.name.clone(),
        value: n.value.clone(),
        label: n.label.clone(),
        note: note.clone(),
        states: states(n).into_iter().map(str::to_owned).collect(),
        place: (place.x, place.y, place.width, place.height),
    })
}

fn states(n: &TreeNode) -> Vec<&'static str> {
    let switch = n.role == TreeRole::Switch;
    let words = [
        (TreeStates::FOCUSED, "focused"),
        (TreeStates::DISABLED, "disabled"),
        (TreeStates::CHECKED, if switch { "on" } else { "checked" }),
        (
            TreeStates::UNCHECKED,
            if switch { "off" } else { "unchecked" },
        ),
        (TreeStates::MIXED, "partly checked"),
        (TreeStates::OPEN, "open"),
        (TreeStates::CLOSED, "closed"),
        (TreeStates::SELECTED, "selected"),
        (TreeStates::BUSY, "busy"),
        (TreeStates::INVALID, "invalid"),
    ];
    let set = words.into_iter().filter(|(bit, _)| n.states.has(*bit));
    set.map(|(_, word)| word).collect()
}

/// A rectangle of the layout (logical points) in pixels of `output`.
fn to_pixels(r: Rect, output: &OutputInfo, scale_milli: u32) -> Rect {
    let scale = f64::from(scale_milli.max(1)) / 1000.0;
    let pixel = |v: i32, origin: i32| (f64::from(v.saturating_sub(origin)) * scale).round() as i32;
    let side = |v: u32| (f64::from(v) * scale).round() as u32;
    Rect::new(
        pixel(r.x, output.x),
        pixel(r.y, output.y),
        side(r.width),
        side(r.height),
    )
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let end = |v: i32, side: u32| i64::from(v) + i64::from(side);
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = end(a.x, a.width).min(end(b.x, b.width)); // physical
    let bottom = end(a.y, a.height).min(end(b.y, b.height));
    let (w, h) = (right - i64::from(x), bottom - i64::from(y)); // physical
    (w > 0 && h > 0).then(|| Rect::new(x, y, w as u32, h as u32))
}

/// The lines of text in `cut` of a picture of the screen, as nodes in the screen's pixels.
fn read_lines(
    frame: &Frame,
    cut: Rect,
    read: &impl Fn(Read) -> Option<Vec<TextLine>>,
) -> Option<Vec<Node>> {
    let whole = Rect::new(0, 0, frame.width, frame.height);
    let cut = intersect(cut, whole)?;
    let part = crop(frame, cut)?;
    let (data, shrink) = jpeg_within(&part, MAX_PICTURE).ok()?;
    let lines = read(Read {
        coding: Coding::Jpeg,
        data,
        screen: true,
    })?;
    let lines = lines.into_iter().map(|l| Node {
        role: TreeRole::Text.word().to_owned(),
        name: l.text,
        place: (
            cut.x + (l.x * shrink) as i32,
            cut.y + (l.y * shrink) as i32,
            l.w * shrink,
            l.h * shrink,
        ),
        ..Node::default()
    });
    Some(lines.collect())
}

/// `cut` (inside the picture) of a picture.
fn crop(frame: &Frame, cut: Rect) -> Option<Frame> {
    let row = frame.width as usize * 4;
    let (x, width) = (cut.x as usize * 4, cut.width as usize * 4);
    let rows = cut.y as usize..cut.y as usize + cut.height as usize;
    let mut data = Vec::with_capacity(width * rows.len());
    for y in rows {
        let start = y * row + x;
        data.extend_from_slice(frame.data.get(start..start + width)?);
    }
    Some(Frame {
        width: cut.width,
        height: cut.height,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_surface::proto::TreeWindow;

    fn output() -> OutputInfo {
        OutputInfo {
            id: OutputId(3),
            x: 1000,
            y: 0,
            width: 8,
            height: 4,
            scale_milli: 2000,
            refresh_millihertz: 60_000,
            primary: true,
            name: "X".into(),
        }
    }

    fn tree(nodes: Vec<TreeNode>, told: bool) -> WholeTree {
        WholeTree {
            ask: 1,
            tree: 1,
            window: TreeWindow {
                window: 1,
                kind: TreeSurface::Window,
                app_id: "a".into(),
                title: "t".into(),
                area: Rect::new(1001, 1, 2, 1),
                output: OutputId(3),
                scale_milli: 2000,
            },
            nodes,
            told,
        }
    }

    #[test]
    fn a_told_window_is_in_pixels_and_says_nothing_empty() {
        let mut switch = TreeNode::new(1, TreeRole::Switch, Rect::new(10, 5, 20, 10));
        switch.name = "Bluetooth".into();
        switch.states = TreeStates(TreeStates::UNCHECKED | TreeStates::FOCUSED);
        let group = TreeNode::new(2, TreeRole::Group, Rect::new(0, 0, 9, 9));
        let secret = TreeNode::new(3, TreeRole::PasswordField, Rect::new(0, 0, 9, 9));
        let told = Told {
            trees: vec![tree(vec![switch, group, secret], true)],
            outputs: vec![output()],
            area: None,
        };
        let seen = windows(Path::new("/nonexistent"), told, |_| None);
        assert_eq!(seen[0].source, Source::Told);
        let roles: Vec<&str> = seen[0].nodes.iter().map(|n| n.role.as_str()).collect();
        assert_eq!(roles, ["switch", "password_field"]);
        assert_eq!(seen[0].nodes[0].place, (22, 12, 40, 20));
        assert_eq!(seen[0].nodes[0].states, ["focused", "off"]);
    }

    #[test]
    fn a_foreign_window_is_cut_out_of_the_picture() {
        // an 8×4 picture whose pixels count up; the window is x 2..6, y 2..4
        let data = (0..32u32).flat_map(u32::to_le_bytes).collect();
        let frame = Frame {
            width: 8,
            height: 4,
            data,
        };
        let place = to_pixels(tree(Vec::new(), false).window.area, &output(), 2000);
        assert_eq!(place, Rect::new(2, 2, 4, 2));
        let part = crop(&frame, place).unwrap();
        let first = |i: usize| part.data[i * 4];
        assert_eq!((part.width, part.height), (4, 2));
        assert_eq!((first(0), first(3), first(4)), (18, 21, 26));
        let half = intersect(place, Rect::new(4, 0, 100, 3)).unwrap();
        assert_eq!(half, Rect::new(4, 2, 2, 1));
        assert_eq!(intersect(place, Rect::new(6, 0, 1, 1)), None);
        // the lines come back in the screen's pixels
        let read = |r: Read| {
            assert_eq!(&r.data[..2], &[0xff, 0xd8]);
            Some(vec![TextLine {
                text: "Rechnung".into(),
                x: 1,
                y: 0,
                w: 3,
                h: 1,
                sure: 90,
                ..TextLine::default()
            }])
        };
        let lines = read_lines(&frame, place, &read).unwrap();
        assert_eq!(lines[0].name, "Rechnung");
        assert_eq!(lines[0].place, (3, 2, 3, 1));
        assert!(read_lines(&frame, place, &|_| None).is_none());
    }

    #[test]
    fn only_a_picture_of_some_size_is_read() {
        let node = |role: &str, w, h| Node {
            role: role.into(),
            place: (4, 5, w, h),
            ..Node::default()
        };
        assert_eq!(
            picture_of(&node("image", 640, 480)),
            Some(Rect::new(4, 5, 640, 480))
        );
        assert_eq!(picture_of(&node("image", 24, 24)), None, "an icon");
        assert_eq!(picture_of(&node("button", 640, 480)), None);
    }

    #[test]
    fn an_answer_stays_within_its_bounds() {
        let many = |n: usize, text: &str| {
            let one = Node {
                name: text.into(),
                ..Node::default()
            };
            vec![one; n]
        };
        let mut room = (3, 100);
        assert_eq!(fitting(many(5, "ab"), &mut room).len(), 3);
        let mut room = (100, 5);
        assert_eq!(fitting(many(5, "ab"), &mut room).len(), 2);
    }
}
