//! Stand-ins of services several tests need.

use ultar_bus::messages::capture::{FocusReply, LookOutcome, LookReply};
use ultar_bus::messages::capture_sight::{Kind, Node, SeenOutcome, SeenReply, Source, Window};
use ultar_svckit::testkit::World;

/// The capture service: a window of the office with an invoice (the compositor left out what is
/// not the helper's to see); `taken` is told of every look. No model sees pictures here.
pub fn serve_capture(world: &World, taken: impl Fn() + Send + 'static) {
    world.serve("system.stand_in", "capture", move |request| {
        let _ = match request.method() {
            "region" => {
                taken();
                let line = Node {
                    role: "text".into(),
                    name: "Invoice 42".into(),
                    ..Node::default()
                };
                let window = Window {
                    kind: Kind::Window,
                    app: "org.ultar.office".into(),
                    title: "Invoice".into(),
                    source: Source::Told,
                    nodes: vec![line],
                };
                let outcome = SeenOutcome::Windows(vec![window]);
                request.reply(&SeenReply { outcome })
            }
            "at" => {
                let outcome = SeenOutcome::Hidden;
                request.reply(&SeenReply { outcome })
            }
            "focus" => request.reply(&FocusReply {
                app: "org.ultar.office".into(),
                title: "Invoice".into(),
            }),
            "look" => {
                let outcome = LookOutcome::Failed;
                request.reply(&LookReply { outcome })
            }
            _ => Ok(()),
        };
    });
}
