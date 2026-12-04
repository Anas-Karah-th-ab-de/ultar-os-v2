//! The two reports the light sleep needs, taken from the bus: `shell.windows` (the apps
//! that show a window, from the shell) and `audio.streams` (the apps with an open sound
//! stream, from the sound server). Both are retained whole sets, so a launcher that starts
//! later hears them at once.
//!
//! The safe side, always: what is not known keeps everything awake. A report that is no
//! checked set, one that cannot be read, lost messages, a lost connection and a broker that
//! came back (it forgot what it retained) all end in [`Launcher::sleep_forget`] – no cell
//! sleeps until **both** reports arrived again. Where cells are not put to sleep
//! (`[sleep] enabled = false`, as shipped) nothing is subscribed at all.

use super::Seen;
use crate::launcher::Launcher;
use ultar_bus::messages::audio::AudioStreams;
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{BusError, Client, Topic, TypedSubscription};

/// The subscriptions of one bus connection of the launcher.
pub(crate) struct Reports {
    windows: Option<TypedSubscription<ShellWindows>>,
    sound: Option<TypedSubscription<AudioStreams>>,
    /// The broker connection what was heard came over; `None`: there is none right now.
    link: Option<u64>,
}

/// The broker connection of `client` right now.
fn link_of(client: &Client) -> Option<u64> {
    client.is_connected().then(|| client.generation())
}

/// Hands every waiting message of `sub` to `take` (`None`: something arrived that cannot be
/// used, or messages were lost); `false` when the subscription ended.
fn each<T: Topic>(sub: Option<&TypedSubscription<T>>, mut take: impl FnMut(Option<T>)) -> bool {
    let Some(sub) = sub else {
        return true;
    };
    loop {
        match sub.try_recv() {
            Ok(Some(message)) => take(Some(message)),
            Ok(None) => return true,
            Err(BusError::Closed) => return false,
            Err(_) => take(None),
        }
    }
}

impl Reports {
    /// Subscribes to both reports over `client`; `None` where cells are not put to sleep.
    /// Whatever was known from a connection before is forgotten first.
    pub(crate) fn follow(client: &Client, launcher: &Launcher) -> Option<Self> {
        if !launcher.sleep_enabled() {
            return None;
        }
        launcher.sleep_forget();
        let link = link_of(client);
        Some(Self {
            windows: client.subscribe().ok(),
            sound: client.subscribe().ok(),
            link,
        })
    }

    /// Passes what arrived on to the launcher; `false` when a subscription ended.
    pub(crate) fn take(&mut self, client: &Client, launcher: &Launcher) -> bool {
        let link = link_of(client);
        if link != self.link {
            // lost, or back on a broker that knows nothing of before
            self.link = link;
            launcher.sleep_forget();
        }
        let pass = |seen: Seen, apps: Option<Vec<String>>| match apps {
            Some(apps) => launcher.sleep_report(seen, &apps),
            None => launcher.sleep_forget(),
        };
        let windows = each(self.windows.as_ref(), |m| {
            pass(
                Seen::Windows,
                m.filter(ShellWindows::is_valid).map(|m| m.apps),
            );
        });
        let sound = each(self.sound.as_ref(), |m| {
            pass(
                Seen::Sound,
                m.filter(AudioStreams::is_valid).map(|m| m.apps),
            );
        });
        windows && sound
    }
}
