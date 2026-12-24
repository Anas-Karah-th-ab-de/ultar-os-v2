//! The app's bus ports. The only service the word processor needs is the device mesh: it
//! reports what is open so the person can continue on another device
//! (`docs/archiv/integration/ultar-mesh.md`, "B4"). Said again only when the place changed; without
//! the mesh (no `--bus`) nothing happens.

use std::time::Duration;
use ultar_bus::messages::mesh::{Activity, SetActivity};
use ultar_bus::Client;

/// Timeout of a report; the mesh may be busy or absent and that must never block the UI.
const TIMEOUT: Duration = Duration::from_millis(300);

/// Tells the device mesh which document is open.
pub struct Mesh {
    bus: Client,
    reported: Option<String>,
}

impl Mesh {
    pub fn new(bus: Client) -> Mesh {
        Mesh {
            bus,
            reported: None,
        }
    }

    /// The bus connection.
    pub fn bus(&self) -> &Client {
        &self.bus
    }

    /// Reports the open document; `uri` carries the place (`files://…#b<block>`), `title` the
    /// window title (data), `path` the launcher's offer of the saved file
    /// (`ultar_pick::offer`; the app names no place).
    pub fn report(&mut self, app_id: &str, title: &str, uri: Option<&str>, path: Option<&str>) {
        if uri.is_none() && path.is_none() {
            return;
        }
        let key = format!("{}\n{}", uri.unwrap_or_default(), path.unwrap_or_default());
        if self.reported.as_deref() == Some(key.as_str()) {
            return;
        }
        let activity = Activity {
            app: app_id.to_owned(),
            title: title.to_owned(),
            uri: uri.map(str::to_owned),
            file: path.map(str::to_owned),
        };
        let _ = self.bus.call(
            &SetActivity {
                activity: Some(activity),
            },
            TIMEOUT,
        );
        self.reported = Some(key);
    }
}
