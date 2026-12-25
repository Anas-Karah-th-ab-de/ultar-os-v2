//! What stands on the screen of the bench: a notification and a page in the browser.

use ultar_bus::messages::capture_sight::{Kind, Node, Source, Window};
use ultar_bus::messages::notify::{Body, Category, Post, Posted, Urgency};
use ultar_bus::Text;

/// A message of the app `sender`.
pub fn message_from(sender: String) -> Posted {
    Posted {
        id: 1,
        timestamp_ms: 0,
        sender,
        post: Post {
            urgency: Urgency::Normal,
            category: Category::Message,
            app_id: "chat".to_owned(),
            title: Text::default(),
            body: Body::Empty,
            actions: Vec::new(),
        },
        show: Default::default(),
    }
}

/// The browser's window with `text` on its page.
pub fn web_page(text: &str) -> Window {
    let line = |text: &str| Node {
        role: "text".to_owned(),
        name: text.to_owned(),
        ..Node::default()
    };
    Window {
        kind: Kind::Window,
        app: "web".to_owned(),
        title: "Angebot".to_owned(),
        source: Source::Told,
        nodes: text.lines().map(line).collect(),
    }
}
