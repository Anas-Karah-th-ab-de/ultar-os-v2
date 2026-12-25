//! State of the About, Users, Apps and Storage pages: the installed release and what their
//! services reported.

use crate::service::system::{AppEntry, Drive, LocalUser};
use ultar_bus::Text;

/// What the Apps page waits for, or why it shows no app.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppsView {
    /// Why the apps could not be read.
    pub error: Option<Text>,
    /// The app whose permission the person is asked about in the system dialog.
    pub asking: Option<String>,
}

/// What the three services reported, or why one could not be read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MoreState {
    /// This image was built without the device mesh (`--without mesh`, tools/vm/ohne-verbund.sh):
    /// its page is not offered.
    pub without_mesh: bool,
    /// Version and build of the installed release (About), `None` when unknown.
    pub release: Option<(String, String)>,
    /// Device code, serial number and the other-hardware warning (About).
    pub identity: crate::service::ident::Identity,
    /// Local users of the account service.
    pub users: Vec<LocalUser>,
    /// Why the users could not be read.
    pub users_error: Option<Text>,
    /// Why the last change of one user (by name) was not made: shown at its row.
    pub user_error: Option<(String, Text)>,
    /// Automatic sign-in can take effect on this device (the account service says so).
    pub auto_login_possible: bool,
    /// A picture is being chosen in Files: (ticket, user).
    pub picture_pick: Option<(String, String)>,
    /// Installed apps with their permissions (launcher).
    pub apps: Vec<AppEntry>,
    /// Why the apps could not be read, and the permission the person is asked about.
    pub apps_view: AppsView,
    /// The default-app choices: (`apps.default.<kind>` key, the installed apps that declare
    /// the kind), from the launcher. The Settings page offers these instead of free text.
    pub candidates: Vec<(String, Vec<String>)>,
    /// Mounted drives (volume service).
    pub drives: Vec<Drive>,
    /// Why the drives could not be read.
    pub drives_error: Option<Text>,
    /// Privacy & security: the overview and the change history.
    pub security: super::security::SecurityView,
    /// Sharing › Developer access.
    pub developer: super::developer::DeveloperView,
}
