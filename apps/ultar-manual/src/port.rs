//! "Ask the helper about this": the section's id to the shell (`shell.ask_about`), over the bus
//! ([`BusAsk`]) or for tests ([`Fake`]).

use ultar_bus::messages::shell::AskAbout;

/// Where the question goes.
pub trait Ask {
    /// Asks the shell to open the helper's sheet about `section`; `false` when it could not be
    /// told (no shell on the bus).
    fn ask(&mut self, section: &str) -> bool;
}

/// Over the bus.
pub struct BusAsk(pub ultar_bus::Client);

impl Ask for BusAsk {
    fn ask(&mut self, section: &str) -> bool {
        let about = AskAbout {
            section: section.to_owned(),
        };
        about.is_valid() && self.0.publish(&about).is_ok()
    }
}

/// For tests and without a bus: keeps what was asked.
#[derive(Debug, Default)]
pub struct Fake {
    /// The sections asked about, in order.
    pub asked: Vec<String>,
    /// There is no shell to tell.
    pub without_shell: bool,
}

impl Ask for Fake {
    fn ask(&mut self, section: &str) -> bool {
        if self.without_shell {
            return false;
        }
        self.asked.push(section.to_owned());
        true
    }
}
