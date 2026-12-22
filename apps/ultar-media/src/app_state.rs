//! Parts of the window's state of the boards MediaVideo and MediaMusic: the play list, the
//! system's picker for a subtitle file, the volume and full screen.

/// The play list the window follows (board MediaMusic).
#[derive(Default)]
pub(crate) struct Listing {
    /// The list.
    pub(crate) list: crate::playlist::PlayList,
    /// The saved lists of the folder.
    pub(crate) saved: Vec<String>,
    /// The saved list followed (`None`: the folder).
    pub(crate) chosen: Option<String>,
    /// The list is shown beside the player.
    pub(crate) shown: bool,
    /// The name of the list to save, while it is asked for.
    pub(crate) naming: Option<String>,
}

/// The system's picker for a subtitle file (`None`: no bus) and whether the last file could
/// not be taken.
#[derive(Default)]
pub(crate) struct Asking {
    pub(crate) picker: Option<ultar_pick::Picker>,
    pub(crate) failed: bool,
}

/// The volume of this app 0.0–1.0, whether it is muted (kept from file to file), and full
/// screen asked for (the binary passes it on to the compositor).
pub(crate) struct Sound {
    pub(crate) volume: f32,
    pub(crate) muted: bool,
    pub(crate) fullscreen: bool,
}
