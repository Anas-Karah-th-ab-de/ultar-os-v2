//! Who signs in by itself at a fresh start: the user the account service marks
//! (`account.users_list`, `LocalUser::auto_login`) – not the old device setting
//! `users.auto_login`, which the account service took over once. Only when the account
//! service says it can take effect (encrypted data partition, unlocked at start) and the
//! credential store has the user; anything doubtful (two marked) means nobody.

use ultar_bus::messages::account_local::LocalUsers;

/// The user that signs in by itself, if any.
pub fn auto_login_user(list: &LocalUsers) -> Option<String> {
    if !list.auto_login_possible {
        return None;
    }
    let mut marked = list.users.iter().filter(|u| u.auto_login);
    let user = marked.next()?;
    (marked.next().is_none() && user.can_sign_in).then(|| user.name.clone())
}

#[cfg(test)]
#[path = "auto_login_tests.rs"]
mod tests;
