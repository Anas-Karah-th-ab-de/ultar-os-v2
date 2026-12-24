//! Round trips, texts and rules of the foreign-apps contract.

use super::*;
use crate::message::{decode, encode};

fn round_trip<T: Message + PartialEq + std::fmt::Debug>(value: &T) {
    let bytes = encode(value).unwrap();
    assert_eq!(&decode::<T>(&bytes).unwrap(), value);
}

#[test]
fn messages_round_trip() {
    let choices = Choices {
        network: NetworkChoice::Internet,
        lan: false,
        folders: vec!["documents".into()],
        microphone: false,
    };
    round_trip(&Install {
        from: InstallFrom::File("/data/ultar/areas/downloads/a.deb".into()),
        choices: choices.clone(),
    });
    round_trip(&InspectReply {
        outcome: InspectOutcome::Found(Inspected {
            source: Source::Deb,
            name: "mousepad".into(),
            version: "0.6.2-1".into(),
            publisher: "Xubuntu Developers".into(),
            size_bytes: 9000,
            verified: false,
            installable: true,
            suggested: Choices::default(),
            signer: String::new(),
            refusal: None,
            not_granted: Vec::new(),
            asks: Vec::new(),
        }),
    });
    round_trip(&Progress {
        job: 7,
        step: Step::Failed(Failure::Refused),
        percent: 40,
        apps: Vec::new(),
    });
    round_trip(&ListReply {
        apps: vec![ForeignApp {
            id: "foreign.deb-mousepad".into(),
            name: "Mousepad".into(),
            names: vec![("ar".into(), "ماوس باد".into())],
            source: Source::Deb,
            package: "mousepad".into(),
            version: "0.6.2-1".into(),
            icon: "/data/ultar/foreign/icons/foreign.deb-mousepad.png".into(),
            choices,
            android: vec![AndroidPermission {
                word: "notifications".into(),
                state: AndroidState::Granted,
                available: true,
            }],
        }],
    });
    round_trip(&InstallReply {
        outcome: InstallOutcome::Started(3),
    });
}

#[test]
fn an_android_inspection_round_trips() {
    round_trip(&InspectReply {
        outcome: InspectOutcome::Found(Inspected {
            source: Source::Apk,
            name: "Calculator".into(),
            version: "1.4.2".into(),
            publisher: String::new(),
            size_bytes: 3_000_000,
            verified: false,
            installable: false,
            suggested: Choices::default(),
            signer: format!("{} Jane Doe", "ab".repeat(32)),
            refusal: Some(Refusal::NeedsArm),
            not_granted: vec!["camera".into()],
            asks: Vec::new(),
        }),
    });
}

#[test]
fn texts_exist_in_every_language_with_the_same_keys() {
    let keys = |src: &str| -> Vec<String> {
        let mut k: Vec<String> = src
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(" = "))
            .map(|l| l.split(" = ").next().unwrap_or_default().to_owned())
            .collect();
        k.sort();
        k
    };
    let ar = keys(LOCALES[0].1);
    assert!(ar.contains(&"foreign.confirm.install".to_owned()));
    for s in Source::ALL {
        assert!(ar.contains(&format!("foreign.source.{}", s.word())));
    }
    for r in Refusal::ALL {
        assert!(
            ar.contains(&format!("foreign.refusal.{}", r.word())),
            "{r:?}"
        );
    }
    for p in ANDROID_NOT_GRANTED.iter().chain(ANDROID_ON_REQUEST.iter()) {
        assert!(ar.contains(&format!("foreign.android.{}", p.1)), "{p:?}");
    }
    for k in [
        "foreign.android.note",
        "foreign.android.open",
        "foreign.android.asks",
        "foreign.android.unavailable",
    ] {
        assert!(ar.contains(&k.to_owned()), "{k}");
    }
    for k in ["foreign.fail.signer_changed", "foreign.fail.older"] {
        assert!(ar.contains(&k.to_owned()));
    }
    // English is built in; German comes as the part `ultar-bus-foreign` of its pack
    let german = include_str!("../../locales/foreign/de.ftl");
    for src in LOCALES[1..].iter().map(|(_, src)| *src).chain([german]) {
        assert_eq!(keys(src), ar);
    }
    assert_eq!(PART.name, "ultar-bus-foreign");
}

#[test]
fn sources_and_choices() {
    for s in Source::ALL {
        assert_eq!(Source::from_word(s.word()), Some(s));
    }
    for now in [Source::Deb, Source::Exe, Source::Msi, Source::Apk] {
        assert!(now.installable());
    }
    assert!(!Source::Unknown.installable());
    assert!(Choices::default().is_valid());
    let lan_without_net = Choices {
        lan: true,
        ..Choices::default()
    };
    assert!(!lan_without_net.is_valid());
    let twice = Choices {
        folders: vec!["documents".into(), "documents".into()],
        ..Choices::default()
    };
    assert!(!twice.is_valid());
    let unknown = Choices {
        folders: vec!["/etc".into()],
        ..Choices::default()
    };
    assert!(!unknown.is_valid());
}

#[test]
fn granting_more_is_noticed_and_taking_back_is_not() {
    let none = Choices::default();
    let net = Choices {
        network: NetworkChoice::Internet,
        ..Choices::default()
    };
    let lan = Choices {
        lan: true,
        ..net.clone()
    };
    let docs = Choices {
        folders: vec!["documents".into()],
        ..net.clone()
    };
    assert!(net.widens(&none) && lan.widens(&net) && docs.widens(&net));
    assert!(
        docs.widens(&lan),
        "a folder is more, even with less network"
    );
    for (after, before) in [(&none, &net), (&net, &lan), (&net, &docs), (&none, &none)] {
        assert!(!after.widens(before), "{after:?} after {before:?}");
    }
}

#[test]
fn android_permissions_are_asked_for_or_never_granted_but_not_both() {
    for (p, w) in ANDROID_ON_REQUEST {
        assert!(ANDROID_WORDS.contains(&w), "{p}");
        assert_eq!(android_word(p), Some(w));
        assert!(!ANDROID_NOT_GRANTED.iter().any(|(n, _)| n == &p), "{p}");
    }
    for w in ANDROID_WORDS {
        assert!(ANDROID_ON_REQUEST.iter().any(|(_, x)| x == &w), "{w}");
    }
    for w in ANDROID_AVAILABLE {
        assert!(ANDROID_WORDS.contains(&w) && android_available(w));
    }
    // the call log and text messages stay out of reach of apps from other systems
    assert_eq!(android_word("android.permission.READ_SMS"), None);
    assert_eq!(android_word("android.permission.READ_CALL_LOG"), None);
    assert_eq!(android_word("android.permission.CALL_PHONE"), Some("phone"));
    // no provider of the system yet: asked for, answered "unavailable", never for show
    assert!(!android_available("location"));
    // the camera service and the contacts service are the providers of these words
    assert!(android_available("camera"));
    assert!(android_available("contacts"));
}

#[test]
fn only_a_plain_line_goes_back_into_a_cell() {
    for ok in [
        "granted",
        "unavailable",
        "none",
        "fix 36.2021000 -37.1343000 410.0 8.5 0.00 0.0 1795173021509",
        "fix 36.2021000 37.1343000 410.0 - 0.00 0.0 1795173021509",
        "list end",
        "list 3 d8a3d8add985d8af 2b393633",
    ] {
        assert!(android_answer_ok(ok), "{ok:?}");
    }
    let long = format!("list end {}", "a".repeat(MAX_ANDROID_LINE));
    for bad in [
        "",
        " granted",
        "1",
        "-",
        "GRANTED",
        "denied\ngranted",
        "list end \u{1b}[2J",
        "list end +963",
        "fix 1,5",
        long.as_str(),
    ] {
        assert!(!android_answer_ok(bad), "{bad:?}");
    }
    let c = CamerasReply {
        apps: vec!["foreign.apk-chat".into()],
    };
    round_trip(&c);
    assert_eq!((Cameras::SERVICE, Cameras::METHOD), ("foreign", "cameras"));
}

#[test]
fn android_messages_round_trip() {
    round_trip(&SetAndroid {
        id: "foreign.apk-chat".into(),
        word: "camera".into(),
        allow: false,
    });
    round_trip(&AndroidLine {
        id: "foreign.apk-chat".into(),
        line: "ask android.permission.POST_NOTIFICATIONS".into(),
    });
    round_trip(&AndroidLineReply {
        answer: ANDROID_GRANTED.into(),
    });
}
