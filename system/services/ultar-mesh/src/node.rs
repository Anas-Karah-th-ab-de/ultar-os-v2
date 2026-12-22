//! One device of the mesh as a state machine: links to other devices, pairing, the
//! clipboard and (in [`crate::offers`]) handing work over. It does no input or output of
//! its own – it is told what happened and answers with [`Effect`]s – so two nodes can be
//! wired together in a test exactly as two devices are over the network.

use crate::device::{self, Device};
use crate::offers::Offers;
use crate::trust::{Joiner, Shower, Shown, Trust};
use crate::view::{ViewEnd, Views};
use crate::wire::{Frame, VERSION};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;
use ultar_bus::messages::agent::Step;
use ultar_bus::messages::mesh::{
    Activity, Capability, ClipboardRemote, DeviceKind, HandoffIncoming, HandoffProgress, MeshState,
    Peer, Right,
};

/// What this device is.
#[derive(Clone, Debug)]
pub struct Config {
    /// Its name (data).
    pub name: String,
    /// Its kind.
    pub kind: DeviceKind,
    /// What it can do.
    pub capabilities: Vec<Capability>,
    /// Ids of the installed apps.
    pub apps: Vec<String>,
    /// Where received files go.
    pub inbox: PathBuf,
    /// Folders whose files may be sent (the person's own folders). Empty: none.
    pub share: Vec<PathBuf>,
    /// It can show its windows on another device.
    pub remote_view: bool,
}

/// What the node wants done.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    /// Send a frame to a linked device.
    Send(String, Frame),
    /// A paired device asks what is shared with it here: ask the launcher
    /// (`launcher.peer_list`), then [`Node::browse_reply`].
    BrowseServe {
        /// Who asks.
        peer: String,
        /// The request.
        id: u64,
        /// The share's name and the folders below it.
        path: Vec<String>,
    },
    /// A paired device answered a request of [`Node::browse`].
    Browsed {
        /// The request.
        id: u64,
        /// It answered.
        ok: bool,
        /// What it shares there.
        items: Vec<ultar_bus::messages::launcher::Listed>,
    },
    /// A paired device asks for one shared file: ask the launcher for a ticket
    /// (`launcher.peer_ticket`), then [`Node::fetch_ready`].
    FetchServe {
        /// Who asks.
        peer: String,
        /// The request.
        id: u64,
        /// The share's name and the names below it.
        path: Vec<String>,
    },
    /// Ask the person: another device offers something.
    Incoming(HandoffIncoming),
    /// An offer changed.
    Progress(HandoffProgress),
    /// Open what arrived (`app` empty: with the default app); report with
    /// [`Node::opened`].
    Open {
        /// The offer.
        offer: u64,
        /// App id.
        app: String,
        /// What to open.
        uri: Option<String>,
    },
    /// Text copied on another device.
    Clipboard(ClipboardRemote),
    /// A picture (PNG) copied on another device.
    ClipboardImage {
        /// The device it was copied on.
        from: String,
        /// The picture.
        png: Vec<u8>,
    },
    /// The entry that came from another device is too old: take it back.
    ClipboardClear,
    /// Tell the person that an entry came from `from_name` (at most one in ten seconds).
    ClipNotice {
        /// Name of the device (data).
        from_name: String,
    },
    /// A job to run for `peer`; report with [`Node::job_done`].
    Run {
        /// Who asked.
        peer: String,
        /// The job.
        id: String,
        /// The program.
        program: String,
        /// Its arguments.
        args: Vec<String>,
    },
    /// A job this device asked for made progress or ended.
    Job(String, Frame),
    /// Let the local model answer for `peer`; report with [`Node::thought`].
    Think {
        /// Who asked.
        peer: String,
        /// The request.
        id: u64,
        /// What the model is and may do.
        system: String,
        /// What it is asked.
        prompt: String,
        /// Longest answer in tokens.
        max_tokens: u32,
    },
    /// A paired device answered a request of [`Node::think`].
    Thought {
        /// The request.
        id: u64,
        /// The device.
        peer: String,
        /// Its model answered.
        ok: bool,
        /// The answer.
        text: String,
    },
    /// Let the local helper do this for `peer`; report with [`Node::acted`].
    Act {
        /// Who asked.
        peer: String,
        /// The request.
        id: u64,
        /// What to do.
        text: String,
    },
    /// A paired device's helper answered a request of [`Node::act`].
    Acted {
        /// The request.
        id: u64,
        /// The device.
        peer: String,
        /// It took the request.
        ok: bool,
        /// What it did.
        steps: Vec<Step>,
    },
    /// A paired device with the right asks to see this device's screen (source: ask the
    /// person, then [`Node::view_accept`] or [`Node::view_refuse`]).
    ViewIncoming {
        /// Who asks.
        peer: String,
        /// The session.
        id: u64,
    },
    /// The session runs: the source streams and the viewer shows width x height pixels.
    ViewStarted {
        /// The other device.
        peer: String,
        /// The session.
        id: u64,
        /// Picture width in pixels.
        width: u32,
        /// Picture height in pixels.
        height: u32,
    },
    /// A damaged rectangle arrived (viewer; `data` are the raw RGBA bytes of `region`).
    ViewFrame {
        /// Who serves.
        peer: String,
        /// The session.
        id: u64,
        /// `x, y, width, height` in pixels.
        region: [u32; 4],
        /// Raw pixels, four bytes each.
        data: Vec<u8>,
    },
    /// The viewer's pointer/keys to inject (source).
    ViewInput {
        /// Who watches.
        peer: String,
        /// The session.
        id: u64,
        /// The event.
        input: String,
    },
    /// A session ended ([`ViewEnd`] says how) (either side).
    ViewEnded {
        /// The other device.
        peer: String,
        /// The session.
        id: u64,
        /// How it ended.
        end: ViewEnd,
    },
    /// A paired device offers a call; the person answers with [`Node::call_answer`].
    CallIncoming(ultar_bus::messages::mesh_calls::CallIncoming),
    /// A call changed on this device.
    CallProgress(ultar_bus::messages::mesh_calls::CallProgress),
    /// One 20 ms of a call's voice from a paired device.
    CallAudio(ultar_bus::messages::mesh_calls::CallAudio),
    /// A notification of a paired device to show here.
    Note(ultar_bus::messages::mesh_calls::NoteRemote),
    /// A paired device wants to play its sound here ("play there").
    MediaIncoming(ultar_bus::messages::mesh_media::MediaIncoming),
    /// One 20 ms of that sound.
    MediaPcm(ultar_bus::messages::mesh_media::MediaPcmIn),
    /// The other end of a "play there" session pressed a control.
    MediaControl(ultar_bus::messages::mesh_media::MediaControl),
    /// A "play there" session ended.
    MediaProgress(ultar_bus::messages::mesh_media::MediaProgress),
    /// This device presents a binding to `peer`: the host asks the account service to sign the
    /// channel's handshake hash and sends the answer with [`Node::fresh_frame`] (6.3b).
    Prove {
        /// The device.
        peer: String,
        /// The channel's handshake hash.
        hash: [u8; 32],
    },
    /// The picture of the mesh changed ([`Node::state`]).
    Changed,
}

pub(crate) struct Link {
    pub(crate) key: Vec<u8>,
    /// The device key the other side proved on this link ([`crate::binding`]).
    pub(crate) bound: Option<crate::binding::DeviceKey>,
    /// Until when that proof holds (Unix seconds; 0 without one).
    pub(crate) bound_until: u64,
    /// The other side presented a binding that does not hold (ended, changed, another key).
    pub(crate) bind_refused: bool,
    /// This channel's handshake hash (set by the runtime).
    pub(crate) hash: Option<[u8; 32]>,
    /// The other side's device key signed this channel's handshake hash.
    pub(crate) fresh: bool,
    pub(crate) device: Option<Device>,
    pub(crate) joiner: Option<Joiner>,
    pub(crate) shower: Option<Shower>,
}

/// One device of the mesh.
pub struct Node {
    pub(crate) id: String,
    pub(crate) key: Vec<u8>,
    pub(crate) config: Config,
    enabled: bool,
    pub(crate) trust: Trust,
    pub(crate) links: BTreeMap<String, Link>,
    pub(crate) shown: Option<Shown>,
    pub(crate) activity: Option<Activity>,
    pub(crate) reported: BTreeMap<String, Activity>,
    pub(crate) offers: Offers,
    pub(crate) clip: crate::clip_share::ClipState,
    pub(crate) remote: crate::remote::Remote,
    pub(crate) views: Views,
    pub(crate) calls: crate::calls::Calls,
    /// Who opens the person's files for this service ([`Node::set_file_gate`]).
    pub(crate) gate: Option<std::sync::Arc<dyn crate::file_gate::FileGate>>,
}

impl Node {
    /// The device with the static public key `key`.
    pub fn new(config: Config, key: &[u8], mut trust: Trust) -> Self {
        trust.wall = crate::binding::now();
        let id = device::id_of(key);
        Self {
            calls: crate::calls::Calls::salted(&id),
            id,
            key: key.to_owned(),
            config,
            enabled: true,
            trust,
            links: BTreeMap::new(),
            shown: None,
            activity: None,
            reported: BTreeMap::new(),
            offers: Offers::default(),
            clip: crate::clip_share::ClipState::default(),
            remote: crate::remote::Remote::default(),
            views: Views::default(),
            gate: None,
        }
    }

    /// The person's files go through `gate` from now on: it opens the one file that is
    /// sent and makes the one that is received. The folders of [`Config`] (`share`,
    /// `inbox`) are not used then – this service needs no folder of the person.
    pub fn set_file_gate(&mut self, gate: Option<std::sync::Arc<dyn crate::file_gate::FileGate>>) {
        self.gate = gate;
    }

    /// This device's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Sets the ids of the installed apps (told to devices linked from now on).
    pub fn set_apps(&mut self, apps: Vec<String>) {
        self.config.apps = apps;
    }

    /// `true` while the mesh is switched on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Switches the mesh on or off; off drops every link.
    pub fn set_enabled(&mut self, on: bool) -> Vec<Effect> {
        self.enabled = on;
        let mut effects = Vec::new();
        if !on {
            self.shown = None;
            let peers: Vec<String> = self.links.keys().cloned().collect();
            for peer in peers {
                effects.extend(self.link_down(&peer));
            }
        }
        effects.push(Effect::Changed);
        effects
    }

    pub(crate) fn paired(&self, peer: &str) -> bool {
        self.links
            .get(peer)
            .is_some_and(|l| self.link_paired(peer, l))
    }

    /// Whether `link` to `peer` counts as paired: paired with this key, the kept device key proved
    /// while that proof holds, and – once the device showed that it signs its channels – this
    /// channel signed too (6.3b).
    pub(crate) fn link_paired(&self, peer: &str, link: &Link) -> bool {
        self.trust.accepts(peer, &link.key, self.proof_of(link))
            && (link.fresh || !self.trust.wants_fresh(peer))
    }

    /// The device key `link` proved, while that proof holds.
    pub(crate) fn proof_of<'a>(&self, link: &'a Link) -> Option<&'a crate::binding::DeviceKey> {
        link.bound
            .as_ref()
            .filter(|_| link.bound_until > self.trust.wall)
    }

    pub(crate) fn allows(&self, peer: &str, right: Right) -> bool {
        self.paired(peer) && self.trust.allows(peer, right)
    }

    pub(crate) fn hello(&self) -> Frame {
        Frame::Hello {
            version: VERSION,
            name: device::clean_name(&self.config.name),
            kind: device::kind_word(self.config.kind).to_owned(),
            caps: self
                .config
                .capabilities
                .iter()
                .map(|c| device::capability_word(*c).to_owned())
                .collect(),
            apps: self.config.apps.clone(),
        }
    }

    /// An encrypted channel to the device with `key` is open.
    pub fn link_up(&mut self, peer: &str, key: &[u8]) -> Vec<Effect> {
        if !self.enabled || peer == self.id || device::id_of(key) != peer {
            return Vec::new();
        }
        let mut effects = self.link_down(peer);
        self.links.insert(
            peer.to_owned(),
            Link {
                key: key.to_owned(),
                bound: None,
                bound_until: 0,
                bind_refused: false,
                hash: None,
                fresh: false,
                device: None,
                joiner: None,
                shower: None,
            },
        );
        effects.push(Effect::Send(peer.to_owned(), self.hello()));
        // The binding goes to devices this one is paired with only: a stranger in the
        // network does not learn the device key.
        if self.trust.knows(peer, key) {
            effects.extend(self.bind_frame(peer));
        }
        effects.push(Effect::Changed);
        effects
    }

    /// The channel to `peer` is gone.
    pub fn link_down(&mut self, peer: &str) -> Vec<Effect> {
        if self.links.remove(peer).is_none() {
            return Vec::new();
        }
        let mut effects = self.drop_offers(peer);
        effects.extend(self.view_clear(peer));
        effects.extend(self.calls.peer_down(peer));
        effects.extend(self.calls.media.peer_down(peer));
        effects.push(Effect::Changed);
        effects
    }

    /// The mesh as this device sees it.
    pub fn state(&self) -> MeshState {
        let mut peers: Vec<Peer> = Vec::new();
        for (id, link) in &self.links {
            let paired = self.link_paired(id, link);
            let known = link.device.as_ref();
            peers.push(Peer {
                id: id.clone(),
                name: known.map_or_else(String::new, |d| d.name.clone()),
                kind: known.map_or(DeviceKind::Other, |d| d.kind),
                capabilities: known.map_or_else(Vec::new, |d| d.capabilities.clone()),
                paired,
                reachable: true,
                rights: self
                    .trust
                    .get(id)
                    .filter(|_| paired)
                    .map_or_else(Vec::new, |p| p.rights.clone()),
            });
        }
        for (id, paired) in self.trust.all() {
            if !self.links.contains_key(id) {
                peers.push(Peer {
                    id: id.clone(),
                    name: paired.name.clone(),
                    kind: device::kind_from(&paired.kind),
                    capabilities: Vec::new(),
                    paired: true,
                    reachable: false,
                    rights: paired.rights.clone(),
                });
            }
        }
        MeshState {
            enabled: self.enabled,
            id: self.id.clone(),
            name: device::clean_name(&self.config.name),
            peers,
        }
    }

    /// Paired devices in reach that are refused: their channel key is the one kept at
    /// pairing, but their device key does not prove the binding kept for them.
    pub fn refused_peers(&self) -> Vec<String> {
        self.links
            .iter()
            .filter(|(id, link)| {
                self.trust.knows(id, &link.key)
                    && !self.trust.accepts(id, &link.key, link.bound.as_ref())
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Forgets the paired device `peer`.
    pub fn unpair(&mut self, peer: &str) -> (bool, Vec<Effect>) {
        if !self.trust.remove(peer) {
            return (false, Vec::new());
        }
        let mut effects = self.drop_offers(peer);
        effects.extend(self.view_revoke(peer, true));
        effects.push(Effect::Changed);
        (true, effects)
    }

    /// Sets what the paired device `peer` may do here.
    pub fn set_rights(&mut self, peer: &str, rights: &[Right]) -> (bool, Vec<Effect>) {
        if !self.trust.set_rights(peer, rights) {
            return (false, Vec::new());
        }
        // Taking the right back ends a running remote view at once.
        let mut effects = if rights.contains(&Right::Control) {
            Vec::new()
        } else {
            self.view_revoke(peer, false)
        };
        effects.push(Effect::Changed);
        (true, effects)
    }

    fn on_hello(&mut self, peer: &str, frame: Frame) -> Vec<Effect> {
        let Frame::Hello {
            name,
            kind,
            caps,
            apps,
            ..
        } = frame
        else {
            return Vec::new();
        };
        let name = device::clean_name(&name);
        self.trust.seen(peer, &name, &kind);
        if let Some(link) = self.links.get_mut(peer) {
            link.device = Some(Device {
                id: peer.to_owned(),
                name,
                kind: device::kind_from(&kind),
                capabilities: device::capabilities_from(&caps),
                apps: apps.into_iter().take(512).collect(),
            });
        }
        vec![Effect::Changed]
    }

    /// A frame arrived from the linked device `peer`.
    pub fn frame(&mut self, peer: &str, frame: Frame, now: Instant) -> Vec<Effect> {
        if !self.enabled || !self.links.contains_key(peer) {
            return Vec::new();
        }
        match frame {
            Frame::Hello { .. } => return self.on_hello(peer, frame),
            Frame::Bind {
                device,
                proof,
                until,
            } => return self.on_bind(peer, &device, &proof, until),
            Frame::Fresh { proof } => return self.on_fresh(peer, &proof),
            Frame::PairStart { .. }
            | Frame::PairReply { .. }
            | Frame::PairConfirm { .. }
            | Frame::PairRefused => return self.on_pairing(peer, frame, now),
            _ => {}
        }
        // Everything else is for paired devices only – and of a device whose device key
        // is kept, only over a link on which it proved that key.
        if !self.paired(peer) {
            return Vec::new();
        }
        match frame {
            Frame::Clip { text, .. } => self.on_clip(peer, text, now),
            Frame::ClipImage(piece) => self.on_clip_image(peer, piece, now),
            Frame::Job { id, program, args } => self.on_job(peer, id, program, args),
            Frame::JobAlive { .. } | Frame::JobDone { .. } | Frame::JobRefused { .. } => {
                vec![Effect::Job(peer.to_owned(), frame)]
            }
            Frame::Think { .. } | Frame::Thought { .. } => self.on_model_frame(peer, frame),
            Frame::Act { .. } | Frame::Acted { .. } => self.on_remote_frame(peer, frame),
            Frame::ViewStart { .. }
            | Frame::ViewRefuse { .. }
            | Frame::ViewAccept { .. }
            | Frame::ViewFrame { .. }
            | Frame::ViewAck { .. }
            | Frame::ViewInput { .. }
            | Frame::ViewStop { .. } => self.on_view_frame(peer, frame),
            Frame::Call { .. }
            | Frame::CallAnswer { .. }
            | Frame::CallEnd { .. }
            | Frame::CallAudio { .. }
            | Frame::Note { .. } => self.on_call_frame(peer, frame),
            Frame::MediaOpen { .. } | Frame::MediaPcm { .. } | Frame::MediaCtl { .. } => {
                self.on_media_frame(peer, frame)
            }
            Frame::Browse { .. }
            | Frame::Browsed { .. }
            | Frame::Fetch { .. }
            | Frame::Fetched { .. } => self.on_browse_frame(peer, frame, now),
            other => self.on_offer_frame(peer, other, now),
        }
    }

    fn on_job(
        &mut self,
        peer: &str,
        id: String,
        program: String,
        args: Vec<String>,
    ) -> Vec<Effect> {
        let can = self.config.capabilities.contains(&Capability::Compute);
        if !can || !self.allows(peer, Right::Compute) {
            return vec![Effect::Send(peer.to_owned(), Frame::JobRefused { id })];
        }
        vec![Effect::Run {
            peer: peer.to_owned(),
            id,
            program,
            args,
        }]
    }

    /// Regular work: offers nobody answered, a code nobody used.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        if self.shown.as_ref().is_some_and(|s| !s.valid(now)) {
            self.shown = None;
        }
        let mut effects = self.poll_hashing(now);
        effects.extend(self.expire_offers(now));
        effects.extend(self.clip_tick(now));
        effects
    }
}
