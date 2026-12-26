//! The list of tools: names, danger, what closes when, seeing the screen.

use super::*;

/// Sending, paying and deleting (and whatever ends or removes something) are always
/// confirmed by the person: a tool of that kind cannot be added as a plain change.
#[test]
fn sending_paying_and_deleting_always_ask_first() {
    const KINDS: [&str; 10] = [
        "send",
        "pay",
        "buy",
        "delete",
        "remove",
        "erase",
        "wipe",
        "format",
        "reset",
        "uninstall",
    ];
    for t in TOOLS {
        let of_kind = t.name.split('_').any(|w| KINDS.contains(&w));
        // sending to the person's own paired devices is the mesh's hand-over, not a message to others
        let own_devices = matches!(t.name, "send_file" | "send_handoff");
        assert!(
            !of_kind || own_devices || t.risk == Risk::Dangerous,
            "{} must ask first",
            t.name
        );
    }
    assert!(
        find("password").is_none() && find("type_password").is_none(),
        "no tool for passwords"
    );
}

/// A name that does not exist is answered with those that share a word with it – seen with a model
/// of 1.7 billion parameters, 25.12.2026: it asked for `screen_lock` and told the person it was done.
#[test]
fn an_unknown_tool_is_answered_with_the_names_like_it() {
    let near = |name: &str| {
        unknown(name)
            .split_once("like it: ")
            .map(|n| n.1.to_owned())
    };
    assert!(near("screen_lock").unwrap().starts_with("lock, "));
    assert!(near("Volume_Set").unwrap().starts_with("set_volume"));
    assert!(near("set_nothing_known").unwrap().split(", ").count() <= NEAR);
    assert_eq!(near("fly_to_the_moon"), None);
    assert!(unknown("screen_lock").contains("nothing was done"));
}

#[test]
fn tools_have_unique_names_and_the_dangerous_ones_are_marked() {
    let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), TOOLS.len());
    let dangerous: Vec<&str> = TOOLS
        .iter()
        .filter(|t| t.risk == Risk::Dangerous)
        .map(|t| t.name)
        .collect();
    assert_eq!(
        dangerous,
        [
            "close_app",
            "send_text",
            "flow_delete",
            "usual_delete",
            "build_package",
            "install_package",
            "web_lookup",
            "office_change",
            "sheet_write",
            "sheet_add",
            "doc_insert",
            "doc_replace",
            "suspend",
            "sign_out",
            "restart",
            "power_off",
            "forget",
            "task_delete"
        ]
    );
    // every area holds a tool, and a switched-off area is shown as such
    let limits = Limits {
        off: vec![Area::Power],
        read_only: true,
        ..Limits::default()
    };
    let all = reach(&limits);
    assert!(!all.acts);
    assert!(limits.closes(find("wifi").unwrap()).is_some());
    assert!(
        limits.closes(find("battery").unwrap()).is_some(),
        "area off"
    );
    assert!(limits.closes(find("network_status").unwrap()).is_none());
    assert!(all.areas.iter().all(|a| !a.tools.is_empty()));
    let off: Vec<Area> = all
        .areas
        .iter()
        .filter(|a| !a.allowed)
        .map(|a| a.area)
        .collect();
    assert_eq!(off, [Area::Power]);
    assert!(find("format_disk").is_none());
    assert_eq!(Call::new("wifi", &[("on", "true")]).arg("on"), "true");
    assert_eq!(Call::new("wifi", &[]).arg("on"), "");
}

#[test]
fn a_locked_screen_leaves_only_harmless_looking_open() {
    let locked = Limits {
        locked: true,
        see_screen: true,
        ..Limits::default()
    };
    for tool in TOOLS.iter() {
        let open = locked.closes(tool).is_none();
        let harmless = tool.risk == Reads && !LOCKED_CLOSED.contains(&tool.name);
        assert_eq!(open, harmless, "{}", tool.name);
    }
    // the harmless ones the person may expect
    for name in ["battery", "network_status", "sound_status", "help"] {
        assert!(locked.closes(find(name).unwrap()).is_none(), "{name}");
    }
    // acting and ending work stay closed, also the dangerous ones
    for name in [
        "wifi",
        "set_volume",
        "lock",
        "power_off",
        "close_app",
        "send_text",
        "open_app",
    ] {
        assert!(locked.closes(find(name).unwrap()).is_some(), "{name}");
    }
    // an unlocked screen is not affected
    assert!(Limits::default().closes(find("wifi").unwrap()).is_none());
}

/// Documents: looking is free, a change is one of the dangerous tools, and the area is
/// one the person switches off like the others.
#[test]
fn documents_are_read_freely_and_changed_only_after_the_person_confirmed() {
    let risk = |name: &str| find(name).map(|t| (t.area, t.risk));
    assert_eq!(risk("office_tools"), Some((Area::Documents, Risk::Reads)));
    assert_eq!(risk("office_read"), Some((Area::Documents, Risk::Reads)));
    assert_eq!(
        risk("office_change"),
        Some((Area::Documents, Risk::Dangerous))
    );
    assert_eq!(
        find("office_change").unwrap().shown_risk(),
        ToolRisk::Confirms
    );
    // the area appears in what the helper reaches, with its switch
    let open = reach(&Limits::default());
    let area = open.areas.iter().find(|a| a.area == Area::Documents);
    let names: Vec<&str> = area
        .unwrap()
        .tools
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names[..3], ["office_tools", "office_read", "office_change"]);
    assert_eq!(names.len(), 12);
    assert_eq!(
        Area::Documents.setting().as_deref(),
        Some("assistant.reach.documents")
    );
    // switched off: every tool of it is closed
    let off = Limits {
        off: vec![Area::Documents],
        ..Limits::default()
    };
    for name in names {
        assert!(off.closes(find(name).unwrap()).is_some(), "{name}");
    }
    // only looking (`assistant.act` off): reading stays, changing is closed
    let look = Limits {
        read_only: true,
        ..Limits::default()
    };
    assert!(look.closes(find("office_read").unwrap()).is_none());
    assert!(look.closes(find("office_change").unwrap()).is_some());
    // a locked screen shows no document
    let locked = Limits {
        locked: true,
        ..Limits::default()
    };
    assert!(locked.closes(find("office_read").unwrap()).is_some());
    assert!(locked.closes(find("office_change").unwrap()).is_some());
    assert_eq!(fixed_answer(OFFICE_AWAY), Some("agent.office.unavailable"));
    assert_eq!(fixed_answer("the settings refused this value"), None);
}

#[test]
fn seeing_the_screen_needs_the_persons_switch() {
    for name in SEEING {
        sees_only_when_allowed(find(name).unwrap());
    }
}

fn sees_only_when_allowed(tool: &Tool) {
    assert_eq!(tool.area, Area::Screen);
    assert_eq!(tool.risk, Risk::Reads);
    // Off (the default): closed even though looking is otherwise allowed.
    let limits = Limits::default();
    assert!(limits.closes(tool).is_some());
    // On: open, also while the helper may only look.
    let on = Limits {
        see_screen: true,
        read_only: true,
        ..Limits::default()
    };
    assert!(on.closes(tool).is_none());
    // A switched-off Screen area closes it still.
    let off = Limits {
        off: vec![Area::Screen],
        see_screen: true,
        ..Limits::default()
    };
    assert!(off.closes(tool).is_some());
}

/// The large model took "switched off by the person: " with nothing behind it for a heading and
/// told the person that every area was switched off (G1, 25.12.2026).
#[test]
fn what_is_open_and_what_is_closed_cannot_be_mixed_up() {
    let open = reach_told(&Limits::default());
    assert!(open.starts_with("you may act; areas open to you: "));
    assert!(
        open.ends_with("; the person switched none of them off"),
        "{open}"
    );
    let limits = Limits {
        off: vec![Area::Network],
        read_only: true,
        ..Limits::default()
    };
    let closed = reach_told(&limits);
    assert!(closed.starts_with("you may only look, not act; "));
    let (areas, off) = closed.split_once("; switched off").unwrap();
    assert!(off.ends_with(&format!("closed to you: {}", Area::Network.id())));
    assert!(!areas.contains(Area::Network.id()), "{closed}");
}
