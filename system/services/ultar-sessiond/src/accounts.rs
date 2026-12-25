//! The accounts as the account service lists them (`account.users`): who is which kernel user,
//! and whose the files of a device are that did not tell people apart before.

use ultar_bus::messages::account_local::{LocalUser, LocalUsers, UserKind};
use ultar_bus::messages::launcher::PersonFront;

/// Every account of the device, as it was said last.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Accounts {
    /// Name, kernel user id and right to administer.
    list: Vec<(String, u32, bool)>,
    /// The list was said, and the credential store agreed.
    said: bool,
}

impl Accounts {
    /// The accounts of `users`.
    pub fn of(users: &LocalUsers) -> Self {
        let one = |u: &LocalUser| (u.name.clone(), u.uid, u.kind == UserKind::Administrator);
        Self {
            list: users.users.iter().map(one).collect(),
            said: users.credentials_available,
        }
    }

    /// Whether this device has no account at all (a phone set up without one). A device keeps
    /// an account once it has one: the last administrator cannot be removed.
    pub fn is_none(&self) -> bool {
        self.said && self.list.is_empty()
    }

    /// Whether the list was said, and `user` is not on it.
    pub fn is_removed(&self, user: &str) -> bool {
        !self.list.is_empty() && !self.list.iter().any(|(name, _, _)| name == user)
    }

    /// What the launcher is told about `user` (`None`: not on the list).
    pub fn front(&self, user: &str) -> Option<PersonFront> {
        let uid = self.list.iter().find(|(name, _, _)| name == user)?.1;
        // user ids are given in order and never again: the smallest is the first administrator
        let administrators = self.list.iter().filter(|(_, _, admin)| *admin);
        Some(PersonFront {
            user: user.to_owned(),
            uid: Some(uid),
            owner: administrators.map(|(_, uid, _)| *uid).min(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::account_local::PictureInfo;

    fn users(list: &[(&str, u32, UserKind)]) -> LocalUsers {
        let one = |(name, uid, kind): &(&str, u32, UserKind)| LocalUser {
            name: (*name).into(),
            uid: *uid,
            display_name: (*name).into(),
            kind: *kind,
            picture: PictureInfo::Initials,
            auto_login: false,
            current: false,
            can_sign_in: true,
        };
        LocalUsers {
            users: list.iter().map(one).collect(),
            credentials_available: true,
            auto_login_possible: false,
        }
    }

    #[test]
    fn the_files_of_before_belong_to_the_first_administrator() {
        let list = users(&[
            ("leila", 1003, UserKind::Administrator),
            ("kid", 1000, UserKind::Standard),
            ("anas", 1001, UserKind::Administrator),
        ]);
        let front = Accounts::of(&list).front("leila").unwrap();
        assert_eq!((front.uid, front.owner), (Some(1003), Some(1001)));
        assert_eq!(Accounts::of(&list).front("ghost"), None);
    }

    #[test]
    fn an_empty_list_removes_nobody() {
        let none = Accounts::of(&users(&[]));
        assert!(!none.is_removed("anas"));
        assert_eq!(none.front("anas"), None);
        assert!(
            none.is_none() && !Accounts::default().is_none(),
            "not said yet"
        );
        let mut unsure = users(&[]);
        unsure.credentials_available = false;
        assert!(!Accounts::of(&unsure).is_none(), "nobody knows");
        let list = Accounts::of(&users(&[("anas", 1000, UserKind::Administrator)]));
        assert!(!list.is_removed("anas") && !list.is_none());
        assert!(list.is_removed("leila"));
    }
}
