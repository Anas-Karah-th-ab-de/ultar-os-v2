//! The topics of the phone shell beside its own: the device mesh (state, an offer's progress, a
//! file that arrived) and the helper's model packs (`model.state`, board CompactHelperModel).

use crate::model::Mobile;
use ultar_bus::messages::mesh;
use ultar_bus::messages::mesh_received::FileReceived;
use ultar_bus::messages::model::ModelState;
use ultar_bus::{Client, Topic, TypedSubscription};

/// The mesh and the model packs.
pub struct Others {
    mesh: Option<TypedSubscription<mesh::MeshState>>,
    progress: Option<TypedSubscription<mesh::HandoffProgress>>,
    received: Option<TypedSubscription<FileReceived>>,
    models: Option<TypedSubscription<ModelState>>,
}

fn next<T: Topic>(sub: &Option<TypedSubscription<T>>) -> Option<T> {
    sub.as_ref()?.try_recv().ok().flatten()
}

impl Others {
    /// Subscribes to each topic.
    pub fn subscribe(client: &Client) -> Others {
        Others {
            mesh: client.subscribe().ok(),
            progress: client.subscribe().ok(),
            received: client.subscribe().ok(),
            models: client.subscribe().ok(),
        }
    }

    /// Takes what arrived; `true` when the model changed.
    pub fn poll(&self, m: &mut Mobile) -> bool {
        let mut changed = false;
        while let Some(state) = next(&self.mesh) {
            m.hardware.mesh = true;
            m.mesh.state = Some(state);
            changed = true;
        }
        while let Some(p) = next(&self.progress) {
            m.mesh.progress(&p, m.now_ms);
            changed = true;
        }
        while let Some(f) = next(&self.received) {
            m.mesh.received(f.uri, m.now_ms);
            changed = true;
        }
        while let Some(state) = next(&self.models) {
            m.status.assistant.set(state);
            changed = true;
        }
        changed
    }
}
