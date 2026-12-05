use super::*;
use ultar_bus::messages::account_local::{LocalUser, PictureInfo, UserKind};

fn user(name: &str, auto_login: bool, can_sign_in: bool) -> LocalUser {
    LocalUser {
        name: name.into(),
        uid: 1000,
        display_name: name.into(),
        kind: UserKind::Standard,
        picture: PictureInfo::Initials,
        auto_login,
        current: false,
        can_sign_in,
    }
}

fn list(users: Vec<LocalUser>, possible: bool) -> LocalUsers {
    LocalUsers {
        users,
        credentials_available: true,
        auto_login_possible: possible,
    }
}

#[test]
fn the_account_service_names_the_user_that_signs_in_by_itself() {
    let one = list(
        vec![user("anas", false, true), user("leila", true, true)],
        true,
    );
    assert_eq!(auto_login_user(&one).as_deref(), Some("leila"));
    // Nobody marked.
    let none = list(vec![user("anas", false, true)], true);
    assert_eq!(auto_login_user(&none), None);
}

#[test]
fn anything_doubtful_means_nobody() {
    // Not an encrypted, unlocked data partition.
    let unsafe_disk = list(vec![user("leila", true, true)], false);
    assert_eq!(auto_login_user(&unsafe_disk), None);
    // The credential store does not know the user.
    let forgotten = list(vec![user("leila", true, false)], true);
    assert_eq!(auto_login_user(&forgotten), None);
    // Two marked (a damaged answer): nobody.
    let two = list(
        vec![user("anas", true, true), user("leila", true, true)],
        true,
    );
    assert_eq!(auto_login_user(&two), None);
}
