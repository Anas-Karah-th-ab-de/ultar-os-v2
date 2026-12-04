//! The old device setting `users.auto_login` (the user that signed in at start without a
//! password). The sign-in screen follows the account service's own marking now; the setting
//! is read once at start and taken over once (`legacy.rs`: only when nobody is marked), then
//! ignored. It was administrator-only in settingsd, so taking it over needs no dialog.

use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::{BusError, Client};

/// The setting: the user that signs in at start (empty: nobody).
pub const AUTO_LOGIN: &str = "users.auto_login";

/// How long one read may take, and how long to wait before trying again.
const WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Longest account name (as [`crate::names::valid_name`]).
const MAX_NAME: usize = 32;

/// The user named by a `users.auto_login` value: a non-empty name of at most 32 bytes;
/// anything else (wrong type, empty, over-long) means nobody – the schema default.
pub fn auto_login_user(value: &SettingValue) -> Option<String> {
    match value {
        SettingValue::Text(name) => {
            let name = name.trim();
            (!name.is_empty() && name.len() <= MAX_NAME).then(|| name.to_owned())
        }
        _ => None,
    }
}

/// The old setting's value read at start: taken over once (see the module text). `true`
/// when a user was marked and the service should publish the users.
pub fn apply(
    accounts: &mut crate::core::Accounts,
    logger: &ultar_service::log::Logger,
    key: &str,
    value: &SettingValue,
) -> bool {
    if key != AUTO_LOGIN {
        return false;
    }
    let taken = accounts.legacy_auto_login(auto_login_user(value));
    if taken {
        logger.log(
            ultar_service::log::Level::Notice,
            "accountd.auto_login_taken",
        );
    }
    taken
}

/// Reads `users.auto_login` once (again until the settings service answers – it may start
/// later) and hands it to `send` (no value: empty, nobody); later changes are not followed.
pub fn feed(
    client: Client,
    mut send: impl FnMut(String, SettingValue) -> bool + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let get = Get {
                key: AUTO_LOGIN.to_owned(),
            };
            let value = loop {
                match client.call(&get, WAIT) {
                    Ok(reply) => break reply.value,
                    Err(BusError::Closed) => return,
                    Err(_) => std::thread::sleep(WAIT),
                }
            };
            let _ = send(
                AUTO_LOGIN.to_owned(),
                value.unwrap_or(SettingValue::Text(String::new())),
            );
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_means_that_user_anything_else_means_nobody() {
        assert_eq!(
            auto_login_user(&SettingValue::Text("anas".into())),
            Some("anas".to_owned())
        );
        assert_eq!(
            auto_login_user(&SettingValue::Text("  anas  ".into())),
            Some("anas".to_owned())
        );
        for bad in [
            SettingValue::Text(String::new()),
            SettingValue::Text("   ".into()),
            SettingValue::Text("x".repeat(33)),
            SettingValue::Flag(true),
            SettingValue::Integer(1000),
        ] {
            assert_eq!(auto_login_user(&bad), None, "{bad:?}");
        }
    }
}
