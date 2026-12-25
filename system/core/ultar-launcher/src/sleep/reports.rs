//! The two reports the light sleep needs, taken from the bus: `shell.windows` (the apps
//! that show a window, from the shell) and `audio.streams` (the apps with an open sound
//! stream, from the sound server). Both are retained whole sets, so a launcher that starts
//! later hears them at once. The first one also says what became of an app that ends by
//! itself ([`crate::unexpected`]).
//!
//! The safe side, always: what is not known keeps everything awake. A report that is no
//! checked set, one that cannot be read, lost messages, a lost connection and a broker that
//! came back (it forgot what it retained) all end in [`Launcher::sleep_forget`] – no cell
//! sleeps until **both** reports arrived again. When the shell or the sound server ends, the
//! broker says so and drops its report (`Topic::WITH_SENDER`): every cell wakes and none
//! sleeps until the next one reported ([`Launcher::sleep_lost`]). Where cells are not put to
//! sleep (`[sleep] enabled = false`, as shipped) only the windows are heard, and not for it.

use super::Seen;
use crate::launcher::Launcher;
use ultar_bus::messages::audio::AudioStreams;
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{BusError, Client, Topic, TypedSubscription};

/// The subscriptions of one bus connection of the launcher.
pub(crate) struct Reports {
    windows: Option<TypedSubscription<ShellWindows>>,
    /// Only where cells are put to sleep.
    sound: Option<TypedSubscription<AudioStreams>>,
    /// The broker connection what was heard came over; `None`: there is none right now.
    link: Option<u64>,
}

/// The broker connection of `client` right now.
fn link_of(client: &Client) -> Option<u64> {
    client.is_connected().then(|| client.generation())
}

/// What came out of a subscription.
enum Came<T> {
    Report(T),
    /// The sender ended, and its report with it.
    Ended,
    /// Something that cannot be used, or messages were lost.
    Unusable,
}

/// Hands everything that waits at `sub` to `take`; `false` when the subscription ended.
fn each<T: Topic>(sub: Option<&TypedSubscription<T>>, mut take: impl FnMut(Came<T>)) -> bool {
    let Some(sub) = sub else {
        return true;
    };
    loop {
        match sub.try_recv() {
            Ok(Some(message)) => take(Came::Report(message)),
            Ok(None) => return true,
            Err(BusError::Closed) => return false,
            Err(BusError::SenderGone(_)) => take(Came::Ended),
            Err(_) => take(Came::Unusable),
        }
    }
}

impl Reports {
    /// Subscribes to the reports over `client`. Whatever the light sleep knew from a
    /// connection before is forgotten first.
    pub(crate) fn follow(client: &Client, launcher: &Launcher) -> Self {
        launcher.sleep_forget();
        let link = link_of(client);
        let sleeps = launcher.sleep_enabled();
        Self {
            windows: client.subscribe().ok(),
            sound: sleeps.then(|| client.subscribe().ok()).flatten(),
            link,
        }
    }

    /// Passes what arrived on to the launcher; `false` when a subscription ended.
    pub(crate) fn take(&mut self, client: &Client, launcher: &Launcher) -> bool {
        let link = link_of(client);
        if link != self.link {
            // lost, or back on a broker that knows nothing of before
            self.link = link;
            launcher.sleep_forget();
        }
        let sleeps = self.sound.is_some();
        let windows = each(self.windows.as_ref(), |came| match came {
            Came::Report(m) if m.is_valid() => {
                launcher.windows_report(&m);
                if sleeps {
                    launcher.sleep_report(Seen::Windows, &m.apps);
                }
            }
            Came::Ended => launcher.sleep_lost(Seen::Windows),
            Came::Report(_) | Came::Unusable => launcher.sleep_forget(),
        });
        let sound = each(self.sound.as_ref(), |came| match came {
            Came::Report(m) if m.is_valid() => launcher.sleep_report(Seen::Sound, &m.apps),
            Came::Ended => launcher.sleep_lost(Seen::Sound),
            Came::Report(_) | Came::Unusable => launcher.sleep_forget(),
        });
        windows && sound
    }
}
