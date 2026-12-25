//! The notifications that wait behind the lock screen: per app how many, and the newest one's
//! text only when the person allows it there (`notifications.lock_screen.show_content`). What
//! may be told of each one the notification service says with it (`Posted::show`).

use std::collections::BTreeMap;
use ultar_bus::messages::notify::{Body, Dismissed, Posted};
use ultar_bus::messages::notify_show::LockShow;
use ultar_bus::{Client, Text, TypedSubscription};

/// Most notifications kept (the oldest go).
const MAX_NOTES: usize = 128;

/// The notifications of one app.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    /// The app.
    pub app_id: String,
    /// How many.
    pub count: usize,
    /// Title and body of the newest, when its text may be shown.
    pub newest: Option<(Text, Body)>,
}

impl Waiting {
    /// `count` notifications of `app_id` without their text.
    pub fn of(app_id: &str, count: usize) -> Waiting {
        Waiting {
            app_id: app_id.to_owned(),
            count,
            newest: None,
        }
    }
}

/// What came while the lock screen program ran, by number (a later one has a higher number).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LockNotes {
    all: BTreeMap<u64, (String, Option<(Text, Body)>)>,
}

impl LockNotes {
    /// A notification came; `true` when the lock screen shows something else now.
    pub fn add(&mut self, posted: Posted) -> bool {
        let text = match posted.show.lock {
            LockShow::Nothing => return self.gone(posted.id),
            LockShow::App => None,
            LockShow::Text => Some((posted.post.title, posted.post.body)),
        };
        self.all.insert(posted.id, (posted.post.app_id, text));
        while self.all.len() > MAX_NOTES {
            self.all.pop_first();
        }
        true
    }

    /// The notification `id` was closed; `true` when it was one of these.
    pub fn gone(&mut self, id: u64) -> bool {
        self.all.remove(&id).is_some()
    }

    /// Per app, the one with the newest notification first.
    pub fn waiting(&self) -> Vec<Waiting> {
        let mut out: Vec<Waiting> = Vec::new();
        for (app, text) in self.all.values().rev() {
            match out.iter_mut().find(|w| &w.app_id == app) {
                Some(w) => w.count += 1,
                None => out.push(Waiting {
                    newest: text.clone(),
                    ..Waiting::of(app, 1)
                }),
            }
        }
        out
    }
}

/// The notifications as the notification service tells of them.
pub struct Follow {
    posted: Option<TypedSubscription<Posted>>,
    dismissed: Option<TypedSubscription<Dismissed>>,
    notes: LockNotes,
}

impl Follow {
    /// Follows them from now on (only what comes while the program runs: its rights allow no
    /// list of them).
    pub fn new(client: Option<&Client>) -> Follow {
        Follow {
            posted: client.and_then(|c| c.subscribe().ok()),
            dismissed: client.and_then(|c| c.subscribe().ok()),
            notes: LockNotes::default(),
        }
    }

    /// Takes what came; `true` when the lock screen shows something else now.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(Ok(Some(p))) = self.posted.as_ref().map(|s| s.try_recv()) {
            changed |= self.notes.add(p);
        }
        while let Some(Ok(Some(d))) = self.dismissed.as_ref().map(|s| s.try_recv()) {
            changed |= self.notes.gone(d.id);
        }
        changed
    }

    /// Per app, the one with the newest notification first.
    pub fn waiting(&self) -> Vec<Waiting> {
        self.notes.waiting()
    }

    /// The person they were for left (one person at a time, OFFEN-PLAN 1.6): nothing of them
    /// stays, not even what is on its way here.
    pub fn clear(&mut self) {
        self.poll();
        self.notes = LockNotes::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::notify::{Category, Post, Urgency};
    use ultar_bus::messages::notify_show::Show;

    fn posted(id: u64, app: &str, lock: LockShow) -> Posted {
        Posted {
            id,
            timestamp_ms: 0,
            sender: String::new(),
            post: Post {
                urgency: Urgency::Normal,
                category: Category::App,
                app_id: app.into(),
                title: Text::key("t"),
                body: Body::Verbatim(format!("text {id}")),
                actions: Vec::new(),
            },
            show: Show { banner: true, lock },
        }
    }

    #[test]
    fn only_what_may_be_told_is_told_and_a_closed_one_is_gone() {
        let mut n = LockNotes::default();
        assert!(!n.add(posted(1, "secret", LockShow::Nothing)));
        assert!(n.add(posted(2, "chat", LockShow::App)));
        assert!(n.add(posted(3, "mail", LockShow::Text)));
        assert!(n.add(posted(4, "chat", LockShow::App)));
        let w = n.waiting();
        assert_eq!(w[0], Waiting::of("chat", 2));
        let text = Some((Text::key("t"), Body::Verbatim("text 3".into())));
        assert_eq!((w[1].count, w[1].newest.clone()), (1, text));
        assert!(n.gone(4) && !n.gone(4));
        assert_eq!(n.waiting()[1], Waiting::of("chat", 1));
        // the same one again, now silent
        assert!(n.add(posted(3, "mail", LockShow::Nothing)));
        assert_eq!(n.waiting().len(), 1);
        for id in 10..400 {
            n.add(posted(id, "flood", LockShow::App));
        }
        assert_eq!(n.waiting(), [Waiting::of("flood", MAX_NOTES)]);
    }
}
