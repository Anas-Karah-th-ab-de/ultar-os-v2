//! A paired device as a place in Files: the read contract (OFFEN-PLAN 9.6c, B34;
//! `ultar_bus::messages::mesh_browse`).
//!
//! * **Asking side** – [`Node::browse`] asks a paired, connected device what it shares with
//!   this one ([`Frame::Browse`]); its answer comes back as [`Effect::Browsed`].
//!   [`Node::fetch`] asks for one shared file ([`Frame::Fetch`]); the device announces the
//!   offer that carries it ([`Frame::Fetched`]) and that offer is taken without asking the
//!   person here – they asked for it – and opened like a file that was sent.
//! * **Answering side** – only a paired device whose key is proven reaches this code
//!   ([`Node::frame`]); what it may see is decided by the launcher alone, from the shares the
//!   person made for exactly that device ([`Effect::BrowseServe`], [`Effect::FetchServe`]).
//!   Nothing is ever written on the answering device.

use crate::node::{Effect, Node};
use crate::offers::send;
use crate::wire::{pack, Frame};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::Listed;
use ultar_bus::messages::mesh::SendOutcome;
use ultar_bus::messages::mesh_browse::path_ok;

/// How long an asked-for file may take to be announced and offered.
pub const FETCH_WAIT: Duration = Duration::from_secs(30);
/// Most fetches waiting at once.
pub const MAX_FETCHES: usize = 16;

/// A file this device asked `peer` for.
#[derive(Clone, Debug)]
pub(crate) struct Fetch {
    peer: String,
    /// The request's id, then that of the offer announced for it.
    id: u64,
    /// The compositor's token for the person's double click.
    pub(crate) token: Option<u64>,
    until: Instant,
}

/// Fetches this device asked for, and the offers announced for them.
#[derive(Default)]
pub struct Fetches {
    asked: Vec<Fetch>,
    announced: Vec<Fetch>,
}

impl Fetches {
    fn keep(list: &mut Vec<Fetch>, now: Instant) {
        list.retain(|f| f.until > now);
        while list.len() > MAX_FETCHES {
            list.remove(0);
        }
    }

    fn take(list: &mut Vec<Fetch>, peer: &str, id: u64, now: Instant) -> Option<Fetch> {
        Self::keep(list, now);
        let at = list.iter().position(|f| f.peer == peer && f.id == id)?;
        Some(list.remove(at))
    }

    /// The fetch of this device that `peer`'s offer `offer` answers (used once).
    pub(crate) fn take_announced(&mut self, peer: &str, offer: u64, now: Instant) -> Option<Fetch> {
        Self::take(&mut self.announced, peer, offer, now)
    }
}

/// `items` cut until a [`Frame::Browsed`] with them fits one frame.
fn fitting(id: u64, mut items: Vec<Listed>) -> Vec<Listed> {
    loop {
        let frame = Frame::Browsed {
            id,
            ok: true,
            items: items.clone(),
        };
        if pack(&frame).is_some() || items.is_empty() {
            return items;
        }
        let keep = items.len() * 3 / 4;
        items.truncate(keep);
    }
}

impl Node {
    fn linked_paired(&self, device: &str) -> bool {
        self.links.contains_key(device) && self.paired(device)
    }

    /// Asks the paired, connected `device` what it shares with this device at `path`; the
    /// request's id, or `None` when it cannot be asked.
    pub fn browse(&mut self, device: &str, path: &[String]) -> Option<(u64, Vec<Effect>)> {
        if !self.linked_paired(device) || !path_ok(path) {
            return None;
        }
        self.remote.last_id += 1;
        let id = self.remote.last_id;
        let frame = Frame::Browse {
            id,
            path: path.to_vec(),
        };
        Some((id, vec![send(device, frame)]))
    }

    /// Asks the paired, connected `device` for its shared file at `path`; what opens it takes the
    /// keyboard with the compositor's `token` for the person's press.
    pub fn fetch(
        &mut self,
        device: &str,
        path: &[String],
        token: Option<u64>,
        now: Instant,
    ) -> Option<Vec<Effect>> {
        if !self.linked_paired(device) || path.is_empty() || !path_ok(path) {
            return None;
        }
        self.remote.last_id += 1;
        let id = self.remote.last_id;
        let fetches = &mut self.offers.fetches;
        fetches.asked.push(Fetch {
            peer: device.to_owned(),
            id,
            token,
            until: now + FETCH_WAIT,
        });
        Fetches::keep(&mut fetches.asked, now);
        let frame = Frame::Fetch {
            id,
            path: path.to_vec(),
        };
        Some(vec![send(device, frame)])
    }

    /// The launcher's answer for `peer`'s request `id` (`None`: nothing to show).
    pub fn browse_reply(&mut self, peer: &str, id: u64, items: Option<Vec<Listed>>) -> Vec<Effect> {
        let frame = match items {
            Some(items) => Frame::Browsed {
                id,
                ok: true,
                items: fitting(id, items),
            },
            None => Frame::Browsed {
                id,
                ok: false,
                items: Vec::new(),
            },
        };
        vec![send(peer, frame)]
    }

    /// The launcher's ticket for the file `peer` asked for with `id` (`None`: not shared):
    /// the file is offered to `peer`, announced as the answer to its fetch.
    pub fn fetch_ready(
        &mut self,
        peer: &str,
        id: u64,
        ticket: Option<&str>,
        now: Instant,
    ) -> Vec<Effect> {
        let Some(ticket) = ticket else {
            return Vec::new();
        };
        let (outcome, effects) = self.send_file(peer, ticket, now);
        let SendOutcome::Offered { offer, .. } = outcome else {
            return Vec::new();
        };
        let mut out = vec![send(peer, Frame::Fetched { id, offer })];
        out.extend(effects);
        out
    }

    pub(crate) fn on_browse_frame(
        &mut self,
        peer: &str,
        frame: Frame,
        now: Instant,
    ) -> Vec<Effect> {
        match frame {
            Frame::Browse { id, path } if path_ok(&path) => vec![Effect::BrowseServe {
                peer: peer.to_owned(),
                id,
                path,
            }],
            Frame::Browse { id, .. } => self.browse_reply(peer, id, None),
            Frame::Browsed { id, ok, items } => vec![Effect::Browsed { id, ok, items }],
            Frame::Fetch { id, path } if !path.is_empty() && path_ok(&path) => {
                vec![Effect::FetchServe {
                    peer: peer.to_owned(),
                    id,
                    path,
                }]
            }
            Frame::Fetched { id, offer } => {
                let fetches = &mut self.offers.fetches;
                if let Some(asked) = Fetches::take(&mut fetches.asked, peer, id, now) {
                    fetches.announced.push(Fetch {
                        id: offer,
                        until: now + FETCH_WAIT,
                        ..asked
                    });
                    Fetches::keep(&mut fetches.announced, now);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::launcher::ItemKind;

    #[test]
    fn a_long_listing_is_cut_to_one_frame() {
        let items: Vec<Listed> = (0..5000)
            .map(|i| Listed {
                name: format!("{i:0>200}"),
                kind: ItemKind::File,
                size: 1,
                modified: 0,
            })
            .collect();
        let cut = fitting(1, items);
        assert!(!cut.is_empty() && cut.len() < 5000);
        assert!(pack(&Frame::Browsed {
            id: 1,
            ok: true,
            items: cut
        })
        .is_some());
    }

    #[test]
    fn an_announced_offer_is_taken_once() {
        let now = Instant::now();
        let mut f = Fetches::default();
        let fetch = |id, until| Fetch {
            peer: "dev".into(),
            id,
            token: Some(7),
            until,
        };
        f.announced.push(fetch(4, now + FETCH_WAIT));
        assert!(f.take_announced("other", 4, now).is_none());
        let taken = f.take_announced("dev", 4, now);
        assert_eq!(taken.and_then(|f| f.token), Some(7));
        assert!(f.take_announced("dev", 4, now).is_none());
        f.announced.push(fetch(5, now));
        let later = now + Duration::from_secs(1);
        assert!(f.take_announced("dev", 5, later).is_none(), "too old");
    }
}
