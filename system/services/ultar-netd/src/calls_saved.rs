//! The Wi-Fi calls added for Settings: `net.join_hidden` (a network that does not send its
//! name, probed for by name), `net.saved` and `net.set_auto_connect` (the saved networks and
//! their "connect automatically"). Answered by the worker like the other Wi-Fi calls.

use crate::wifi::core::Command;
use crate::wifi::saved::Choice;
use ultar_bus::messages::net::{
    JoinHidden, JoinOutcome, JoinReply, JoinSignIn, JoinSignInReply, NetReply, Saved, SavedNetwork,
    SavedReply, SetAutoConnect, WifiSecurity,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_netproto::ie::Security;
use zeroize::Zeroizing;

/// The security a person can choose for a hidden network (`None`: not joinable here).
pub fn chosen(s: WifiSecurity) -> Option<Security> {
    match s {
        WifiSecurity::Open => Some(Security::Open),
        WifiSecurity::Wpa2Personal => Some(Security::Wpa2Personal),
        WifiSecurity::Wpa2Wpa3Personal => Some(Security::Wpa2Wpa3Personal),
        WifiSecurity::Wpa3Personal => Some(Security::Wpa3Personal),
        WifiSecurity::Enterprise | WifiSecurity::Legacy | WifiSecurity::Other => None,
    }
}

fn saved_network((ssid, c): (Vec<u8>, Choice)) -> SavedNetwork {
    SavedNetwork {
        ssid: String::from_utf8_lossy(&ssid).into_owned(),
        auto_connect: c.auto_connect,
        hidden: c.hidden,
    }
}

fn join_hidden(request: IncomingRequest) -> Option<Command> {
    let Ok(j) = request.decode::<JoinHidden>() else {
        let _ = request.fail(ErrorCode::BadPayload);
        return None;
    };
    let refuse = |request: IncomingRequest, outcome| {
        let _ = request.reply(&JoinReply { outcome });
        None
    };
    let Some(security) = chosen(j.security) else {
        return refuse(request, JoinOutcome::Unsupported);
    };
    // an open network takes no password; a secured one needs one
    let secret = (security != Security::Open)
        .then(|| j.secret.map(|s| Zeroizing::new(s.expose().to_owned())))
        .flatten();
    if security != Security::Open && secret.is_none() {
        return refuse(request, JoinOutcome::PasswordNeeded);
    }
    Some(Command::JoinHidden {
        ssid: j.ssid.into_bytes(),
        security,
        secret,
        remember: j.remember,
        reply: Box::new(move |outcome| {
            let _ = request.reply(&JoinReply { outcome });
        }),
    })
}

/// One of the calls of this module (`None`: answered already; `Err`: not one of them, the
/// request comes back boxed – it carries its descriptors and is large).
pub fn command(request: IncomingRequest) -> Result<Option<Command>, Box<IncomingRequest>> {
    let method = request.method().to_owned();
    if method == JoinHidden::METHOD {
        return Ok(join_hidden(request));
    }
    if method == JoinSignIn::METHOD {
        let Ok(j) = request.decode::<JoinSignIn>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return Ok(None);
        };
        let reply = Box::new(move |(outcome, problem)| {
            let _ = request.reply(&JoinSignInReply { outcome, problem });
        });
        let ssid = j.ssid.into_bytes();
        let command = crate::wifi::sign_in::command(ssid, j.sign_in, j.remember, reply);
        return Ok(Some(command));
    }
    if method == Saved::METHOD {
        if request.decode::<Saved>().is_err() {
            let _ = request.fail(ErrorCode::BadPayload);
            return Ok(None);
        }
        return Ok(Some(Command::Saved(Box::new(move |list| {
            let networks = list.into_iter().map(saved_network).collect();
            let _ = request.reply(&SavedReply { networks });
        }))));
    }
    if method == SetAutoConnect::METHOD {
        let Ok(s) = request.decode::<SetAutoConnect>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return Ok(None);
        };
        let reply = Box::new(move |outcome| {
            let _ = request.reply(&NetReply { outcome });
        });
        return Ok(Some(Command::SetAuto(s.ssid.into_bytes(), s.on, reply)));
    }
    Err(Box::new(request))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_personal_security_can_be_chosen_for_a_hidden_network() {
        assert_eq!(chosen(WifiSecurity::Open), Some(Security::Open));
        assert_eq!(
            chosen(WifiSecurity::Wpa3Personal),
            Some(Security::Wpa3Personal)
        );
        assert_eq!(chosen(WifiSecurity::Enterprise), None);
        assert_eq!(chosen(WifiSecurity::Legacy), None);
        let s = saved_network((
            b"attic".to_vec(),
            Choice {
                auto_connect: false,
                hidden: true,
            },
        ));
        assert_eq!(
            (s.ssid.as_str(), s.auto_connect, s.hidden),
            ("attic", false, true)
        );
    }
}
