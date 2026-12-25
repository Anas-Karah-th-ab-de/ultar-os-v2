//! The clicks of Settings › Network beside the connection itself: the rules per network, the
//! sign-in (802.1X), the VPN, sharing the internet – and an app's networks on the Apps page
//! (part of [`super::Act`]; draft boards of wave 4).

use crate::state::net::KeyFile;

/// Such a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NetAct {
    /// The network whose rule is shown.
    RuleOf,
    /// What it is for.
    Role,
    /// Whom it belongs to.
    Trust,
    /// It is metered.
    Metered,
    /// Its rank and its names (a dialog).
    More,
    /// The networks app `n` may use.
    AppNetworks(usize),
    /// Network `n` in the dialog of an app's networks.
    AppPick(usize),
    /// How to sign in.
    SignInMethod,
    /// Choose a file for the sign-in.
    SignInFile(KeyFile),
    /// Save the sign-in and connect by itself.
    SignInRemember,
    /// Set up the sign-in at a cable.
    Cable,
    /// Take it away.
    CableRemove,
    /// Add a tunnel from its file.
    VpnImport,
    /// Tunnel `n` on or off.
    VpnSwitch(usize),
    /// Remove tunnel `n`.
    VpnRemove(usize),
    /// Share the internet.
    Share,
    /// The guests reach the own network too.
    ShareLan,
    /// Share it from the start.
    ShareAtStart,
    /// The band of the hotspot.
    ShareBand,
    /// Show the guests' password, or hide it.
    SharePassword,
    /// Name and password of the hotspot (a dialog).
    ShareEdit,
}

impl NetAct {
    /// Its CLICKS.md id.
    pub const fn id(self) -> &'static str {
        match self {
            Self::RuleOf => "network.rule.of",
            Self::Role => "network.rule.role",
            Self::Trust => "network.rule.trust",
            Self::Metered => "network.rule.metered",
            Self::More => "network.rule.more",
            Self::AppNetworks(_) => "apps.networks",
            Self::AppPick(_) => "apps.networks.pick",
            Self::SignInMethod => "network.signin.method",
            Self::SignInFile(_) => "network.signin.file",
            Self::SignInRemember => "network.signin.remember",
            Self::Cable => "network.signin.cable",
            Self::CableRemove => "network.signin.cable.remove",
            Self::VpnImport => "network.vpn.import",
            Self::VpnSwitch(_) => "network.vpn.switch",
            Self::VpnRemove(_) => "network.vpn.remove",
            Self::Share => "network.share",
            Self::ShareLan => "network.share.lan",
            Self::ShareAtStart => "network.share.at_start",
            Self::ShareBand => "network.share.band",
            Self::SharePassword => "network.share.password",
            Self::ShareEdit => "network.share.edit",
        }
    }
}
