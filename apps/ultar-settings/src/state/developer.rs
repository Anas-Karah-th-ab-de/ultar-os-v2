//! State of Sharing › Developer access: the switch as its service sees it, the allowed keys
//! and the change that waits for an administrator in the system dialog; beside it the test mode.

use ultar_bus::messages::ssh::{KeyInfo, SshState};

/// What the page shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeveloperView {
    /// `ssh.state` (`None`: this device has no developer access).
    pub state: Option<SshState>,
    /// The allowed keys, in the service's order.
    pub keys: Vec<KeyInfo>,
    /// A change of the list waits for the answer in the system dialog; it says what is said
    /// when it is done.
    pub asking: Option<&'static str>,
    /// The test mode for one's own applications.
    pub test: super::app_test::AppTestView,
}
