//! Round trips and limits of the launcher contract.

use super::*;
use crate::message::{decode_versioned, encode};

fn round<T: Message + Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
    value: &T,
) {
    let back: T = decode_versioned(T::VERSION, &encode(value).unwrap()).unwrap();
    assert_eq!(&back, value);
}

#[test]
fn messages_round_trip_and_words_are_distinct() {
    round(&ListReply {
        apps: vec![AppStatus {
            app: "camera".into(),
            uid: 20001,
            profile: "app.system".into(),
            version: "1.0.0".into(),
            instances: vec![InstanceStatus {
                role: Role::Service,
                state: InstanceState::Backoff,
                pid: 0,
                restarts: 2,
                last_exit: Some(Exit::Setup(121)),
            }],
            size_bytes: Some(u64::MAX),
        }],
    });
    round(&Start {
        app: "camera".into(),
        role: Role::Ui,
        activation_token: Some(u64::MAX),
        uri: Some("trash:///".into()),
        new_window: true,
    });
    round(&StartV1 {
        app: "camera".into(),
        role: Role::Ui,
        activation_token: None,
    });
    assert_eq!(<Start as Message>::VERSION, 2);
    round(&PermissionsReply {
        declared: vec![PermissionState {
            name: "network".into(),
            granted: false,
        }],
        bus: vec!["notify.post".into()],
        files: vec!["media:pictures:rw".into()],
    });
    round(&Uninstall {
        app: "x".into(),
        keep_data: true,
    });
    let states = [
        InstanceState::Starting,
        InstanceState::Running,
        InstanceState::Stopping,
        InstanceState::Backoff,
        InstanceState::Stopped,
        InstanceState::Crashed,
        InstanceState::Failed,
    ];
    let words: std::collections::BTreeSet<&str> = states.iter().map(|s| s.word()).collect();
    assert_eq!(words.len(), states.len());
    assert_eq!(states.iter().filter(|s| s.is_active()).count(), 3);
    assert_ne!(Role::Ui.word(), Role::Service.word());
    assert_eq!(<Install as Call>::METHOD, "install");
    assert_eq!(<Revoke as Call>::SERVICE, SERVICE);
}

#[test]
fn default_app_calls_round_trip() {
    round(&Resolve {
        uri: "https://example.org/a".into(),
    });
    round(&ResolveReply {
        app: Some("browser".into()),
    });
    round(&ResolveReply { app: None });
    round(&Candidates { kind: Kind::Photos });
    round(&CandidatesReply {
        apps: vec!["images".into(), "acme.viewer".into()],
    });
    assert_eq!(<Resolve as Call>::METHOD, "resolve");
    assert_eq!(<Candidates as Call>::METHOD, "candidates");
    assert_eq!(<Resolve as Call>::SERVICE, SERVICE);
}

#[test]
fn kinds_have_distinct_words_keys_and_defaults() {
    let words: std::collections::BTreeSet<&str> = Kind::ALL.iter().map(|k| k.word()).collect();
    assert_eq!(words.len(), Kind::ALL.len());
    for kind in Kind::ALL {
        assert_eq!(Kind::from_word(kind.word()), Some(kind));
        assert_eq!(kind.key(), format!("apps.default.{}", kind.word()));
        assert!(!kind.default_app().is_empty());
        assert!(!kind.schemes().is_empty());
    }
    assert_eq!(Kind::from_word("nope"), None);
    assert_eq!(Kind::Web.key(), "apps.default.web");
    assert_eq!(Kind::Music.default_app(), Kind::Video.default_app());
    assert!(Kind::Web.schemes().contains(&"https"));
    assert!(Kind::Documents.schemes().contains(&"file"));
}

#[test]
fn uris_name_their_kind() {
    for (uri, kind) in [
        ("https://example.org/a", Kind::Web),
        ("mailto:a@example.org", Kind::Mail),
        ("calendar://event/1", Kind::Calendar),
        ("file:///m/u/song.mp3", Kind::Music),
        ("file:///m/u/film.mkv", Kind::Video),
        ("file:///m/u/pic.JPG", Kind::Photos),
        ("file:///m/u/doc.pdf", Kind::Documents),
    ] {
        assert_eq!(kind_of_uri(uri), Some(kind), "{uri}");
    }
    for uri in ["trash:///", "file:///m/u/folder", "file:///m/u/a.zip", ""] {
        assert_eq!(kind_of_uri(uri), None, "{uri}");
    }
}

fn sized(size_bytes: Option<u64>) -> ListReply {
    ListReply {
        apps: vec![AppStatus {
            app: "a".into(),
            uid: 1,
            profile: "p".into(),
            version: "1".into(),
            instances: Vec::new(),
            size_bytes,
        }],
    }
}

/// The size is the last field of an app; the layout changed, so the version did.
#[test]
fn the_list_carries_the_measured_size_in_version_2() {
    assert_eq!(<ListReply as Message>::VERSION, 2);
    assert_eq!(<List as Message>::VERSION, 1);
    let head = [1, 1, b'a', 1, 1, b'p', 1, b'1', 0];
    let unknown = encode(&sized(None)).unwrap();
    assert_eq!(unknown, [&head[..], &[0]].concat());
    let known = encode(&sized(Some(300))).unwrap();
    assert_eq!(known, [&head[..], &[1, 0xAC, 0x02]].concat());
    for reply in [sized(None), sized(Some(300)), sized(Some(0))] {
        round(&reply);
    }
    // A version-1 answer (no size) is refused, not misread.
    assert!(decode_versioned::<ListReply>(1, &head).is_err());
    assert!(decode_versioned::<ListReply>(2, &head).is_err());
}

#[test]
fn only_the_system_prefix_before_a_one_part_id_is_dropped() {
    assert_eq!(launcher_id("org.ultar.files"), "files");
    assert_eq!(launcher_id("files"), "files");
    assert_eq!(
        launcher_id("km-code-craft.appbuilder"),
        "km-code-craft.appbuilder"
    );
    assert_eq!(launcher_id("org.ultar.a.b"), "org.ultar.a.b");
    assert_eq!(launcher_id("org.ultar."), "org.ultar.");
}

/// The question before the Store changes what is installed and the notifications about what an
/// app could not save and about one that ended by itself have the same keys in every language;
/// the error code is one of its own.
#[test]
fn the_confirmation_texts_and_the_declined_code() {
    fn keys(source: &str) -> Vec<&str> {
        let mut keys: Vec<&str> = source
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(" = "))
            .filter_map(|l| l.split(" = ").next())
            .collect();
        keys.sort_unstable();
        keys
    }
    assert_eq!(PART.name, "ultar-bus-launcher");
    let reference = keys(PART.ar);
    assert_eq!(reference.len(), 21);
    let german = include_str!("../../locales/launcher/de.ftl");
    for source in [PART.en, german] {
        assert_eq!(keys(source), reference);
    }
    let ours = ["launcher.confirm.", "launcher.unsaved.", "launcher.fell."];
    assert!(reference
        .iter()
        .all(|k| ours.iter().any(|o| k.starts_with(o))));
    let codes = [
        ERROR_UNKNOWN_APP,
        ERROR_NOT_DECLARED,
        ERROR_NOT_GRANTABLE,
        ERROR_PACKAGE_REFUSED,
        ERROR_PLATFORM,
        ERROR_LIMIT,
        ERROR_START_FAILED,
        ERROR_SHUTTING_DOWN,
        ERROR_STORAGE,
        ERROR_NOT_GRANTED,
        ERROR_INVALID,
        ERROR_NO_OPEN,
        ERROR_BUSY,
        ERROR_PROTECTED,
        ERROR_NO_SPACE,
    ];
    assert!(!codes.contains(&ERROR_DECLINED));
    assert_ne!(STORE_METHOD, ADMIN_METHOD);
}
