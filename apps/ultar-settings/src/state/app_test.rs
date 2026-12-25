//! State of Sharing › "Test your application" (OFFEN-PLAN 5.16): the wish as it is typed, where
//! the test stands and the last report.

use ultar_bus::messages::apptest::{Phase, Report, TestState};
use ultar_bus::Text;

/// What the page shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppTestView {
    /// `apptest.state` (`None`: this device has no test mode).
    pub state: Option<TestState>,
    /// The test that runs, or the last one.
    pub report: Report,
    /// The address typed.
    pub address: String,
    /// More ports typed.
    pub ports: String,
    /// The service reads the wish and looks the name up.
    pub starting: bool,
    /// Why the last wish could not be asked for.
    pub refused: Option<Text>,
    /// The decisions of the gate are shown.
    pub journal: bool,
}

impl AppTestView {
    /// Where the test stands.
    pub fn phase(&self) -> Phase {
        self.state.map(|s| s.phase).unwrap_or_default()
    }

    /// Nothing else can be started now.
    pub fn busy(&self) -> bool {
        self.starting || matches!(self.phase(), Phase::Asking | Phase::Running)
    }
}
