use super::*;

#[test]
fn a_confined_service_is_read_with_every_key() {
    let text = r#"
exec = "/usr/bin/ultar-logd"
args = ["--dir", "/data/ultar/log"]
after = ["bus"]
user = 802
groups = [801, 803]
rights = ["manage_groups", "set_id"]
slice = "session"
dirs = ["/data/ultar/log"]
public_dirs = ["/run/ultar/log"]
notify = true
start_timeout_ms = 5000
stop_timeout_ms = 2000
[cgroup]
"memory.max" = "48M"
"#;
    let spec = ServiceSpec::parse(text, "logd").unwrap();
    assert_eq!(spec.name, "logd");
    let confinement = &spec.confinement;
    assert_eq!((confinement.uid, confinement.gid), (Some(802), Some(802)));
    assert_eq!(confinement.groups, vec![801, 803]);
    assert_eq!(confinement.rights, (1 << 7) | (1 << 8));
    assert_eq!(confinement.slice, Slice::Session);
    assert_eq!(confinement.limits["memory.max"], "48M");
    assert_eq!(
        spec.confinement.dirs,
        vec![PathBuf::from("/data/ultar/log")]
    );
    assert_eq!(
        spec.confinement.public_dirs,
        vec![PathBuf::from("/run/ultar/log")]
    );
    assert!(spec.life.notify);
    assert_eq!(
        (spec.life.start_timeout_ms, spec.life.stop_timeout_ms),
        (5000, Some(2000))
    );
}

#[test]
fn defaults_are_root_without_rights_in_the_system_slice() {
    let spec = ServiceSpec::parse("exec = \"/bin/true\"", "t").unwrap();
    assert_eq!(spec.confinement, Confinement::default());
    assert_eq!(spec.life.start_timeout_ms, DEFAULT_START_TIMEOUT_MS);
    assert!(!spec.life.notify && spec.life.restart == Restart::Always);
    assert_eq!(rights_mask(&["all".to_owned()]), Ok(ALL_RIGHTS));
}

#[test]
fn faulty_files_are_refused_as_a_whole() {
    let cases: [(&str, &str); 11] = [
        ("exec = \"/bin/true\"\nfrob = 1", "syntax"),
        ("exec = \"/bin/true\"\nrights = [\"root\"]", "unknown right"),
        ("exec = \"bin/true\"", "path"),
        ("exec = \"/bin/true\"\ndirs = [\"rel\"]", "path"),
        (
            "exec = \"/bin/true\"\ndirs = [\"/a\"]\nowners_kept = [\"/a/b\", \"/ab\"]",
            "path",
        ),
        ("exec = \"/bin/true\"\nname = \"Bad Name\"", "name"),
        ("exec = \"/bin/true\"\nafter = [\"../x\"]", "name"),
        ("exec = \"/bin/true\"\nstart_timeout_ms = 0", "bounds"),
        ("exec = \"/bin/true\"\nstop_timeout_ms = 600001", "bounds"),
        ("exec = \"/bin/true\"\nuser = -1", "syntax"),
        ("exec = \"/bin/true\"\nslice = \"cells\"", "syntax"),
    ];
    for (text, expected) in cases {
        let error = ServiceSpec::parse(text, "t").unwrap_err().to_string();
        assert!(error.contains(expected), "{text:?}: {error}");
    }
    let groups: Vec<String> = (0..=ultar_sys::MAX_GROUPS).map(|n| n.to_string()).collect();
    let text = format!("exec = \"/bin/true\"\ngroups = [{}]", groups.join(","));
    assert_eq!(
        ServiceSpec::parse(&text, "t"),
        Err(SpecError::Bound("groups"))
    );
}

#[test]
fn a_one_time_step_says_what_it_does() {
    let ok =
        "exec = \"/bin/true\"\noneshot = true\ndescription = \"registers the system app files\"";
    let spec = ServiceSpec::parse(ok, "t").unwrap();
    assert_eq!(
        spec.life.description.as_deref(),
        Some("registers the system app files")
    );
    assert_eq!(
        ServiceSpec::parse("exec = \"/bin/true\"", "t")
            .unwrap()
            .life
            .description,
        None
    );
    let long = "x".repeat(MAX_DESCRIPTION + 1);
    for bad in ["", "a\\u001bb", long.as_str()] {
        let text = format!("exec = \"/bin/true\"\ndescription = \"{bad}\"");
        assert_eq!(
            ServiceSpec::parse(&text, "t"),
            Err(SpecError::Bound("description")),
            "{bad:?}"
        );
    }
}

#[test]
fn a_directory_is_read_in_name_order_and_a_second_name_is_refused() {
    let dir = std::env::temp_dir().join(format!("ultar-init-spec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.toml"), "exec = \"/bin/b\"").unwrap();
    std::fs::write(dir.join("a.toml"), "exec = \"/bin/a\"").unwrap();
    std::fs::write(dir.join("c.toml"), "name = \"a\"\nexec = \"/bin/c\"").unwrap();
    std::fs::write(dir.join("d.toml"), "exec = 1").unwrap();
    std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
    let (specs, refused) = load_dir(std::slice::from_ref(&dir));
    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(refused.len(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_shipped_service_files_parse() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/services");
    let (specs, refused) = load_dir(&[dir]);
    assert!(refused.is_empty(), "{refused:?}");
    assert!(specs.len() >= 4);
}

#[test]
fn boot_profiles_decide_which_services_exist_and_start() {
    let plain = ServiceSpec::parse("exec = \"/usr/bin/a\"", "a").unwrap();
    assert!(plain
        .clone()
        .in_profile("system")
        .is_some_and(|s| !s.life.manual));
    assert!(plain.in_profile("installer").is_none());
    let manual = ServiceSpec::parse("exec = \"/usr/bin/a\"\nmanual = true", "a").unwrap();
    assert!(manual
        .clone()
        .in_profile("system")
        .is_some_and(|s| s.life.manual));
    assert!(manual.in_profile("installer").is_none());
    let both = "exec = \"/usr/bin/c\"\n[profiles]\nsystem = \"manual\"\ninstaller = \"start\"\n";
    let both = ServiceSpec::parse(both, "c").unwrap();
    assert!(both.life.manual);
    assert!(both
        .clone()
        .in_profile("system")
        .is_some_and(|s| s.life.manual));
    assert!(both
        .clone()
        .in_profile("installer")
        .is_some_and(|s| !s.life.manual));
    assert!(both.in_profile("rescue").is_none());
    let only = ServiceSpec::parse(
        "exec = \"/usr/bin/i\"\n[profiles]\ninstaller = \"start\"\n",
        "i",
    )
    .unwrap();
    assert!(only.clone().in_profile("system").is_none());
    assert!(only.in_profile("installer").is_some());
}

#[test]
fn faulty_profile_tables_are_refused() {
    let refused = |text: &str| ServiceSpec::parse(text, "x").is_err();
    assert!(refused(
        "exec = \"/a\"\nmanual = true\n[profiles]\ninstaller = \"start\"\n"
    ));
    assert!(refused("exec = \"/a\"\n[profiles]\n"));
    assert!(refused(
        "exec = \"/a\"\n[profiles]\ninstaller = \"sometimes\"\n"
    ));
    assert!(refused("exec = \"/a\"\n[profiles]\n\"../x\" = \"start\"\n"));
    let many: String = (0..9).map(|i| format!("p{i} = \"start\"\n")).collect();
    assert!(refused(&format!("exec = \"/a\"\n[profiles]\n{many}")));
}

#[test]
fn the_internal_right_compute_is_kept_only_by_the_services_fixed_at_the_factory() {
    let file = "exec = \"/usr/bin/a\"\nuser = 810\nmanual = true\nrights = [\"compute\"]\n";
    // the model service: it may keep it, and may still be switched by the model bridge
    let llm = ServiceSpec::parse(&format!("{file}switch = \"system.llmbus\""), "llm").unwrap();
    assert_eq!(llm.confinement.rights, 1 << 15);
    // any other service file that asks for it is refused, switched or not
    assert!(ServiceSpec::parse(file, "a").is_err());
    assert!(ServiceSpec::parse(&format!("{file}switch = \"system.llmbus\""), "helper").is_err());
    assert_eq!(COMPUTE_SERVICES, ["llm", "voiced", "ocrd"]);
    // speech and text recognition for the NPU's node
    assert!(ServiceSpec::parse(file, "voiced").is_ok());
    assert!(ServiceSpec::parse(file, "ocrd").is_ok());
}

#[test]
fn the_internal_right_device_nodes_is_kept_only_by_the_seat_service() {
    let file = "exec = \"/usr/bin/a\"\nuser = 848\nrights = [\"device_nodes\"]\n";
    let seat = ServiceSpec::parse(file, "seat").unwrap();
    assert_eq!(seat.confinement.rights, 1 << 16);
    assert!(!seat.confinement.root_on_linux);
    assert!(ServiceSpec::parse(file, "a").is_err());
    assert_eq!(DEVICE_NODE_SERVICES, ["seat"]);
    assert_eq!(RIGHT_NAMES.len(), 20);
    assert_eq!(ALL_RIGHTS, (1 << RIGHT_NAMES.len()) - 1);
}

#[test]
fn the_internal_right_device_consent_is_kept_only_by_the_device_service() {
    let file = "exec = \"/usr/bin/a\"\nuser = 804\nrights = [\"device_consent\"]\n";
    let devd = ServiceSpec::parse(file, "devd").unwrap();
    assert_eq!(devd.confinement.rights, 1 << 18);
    assert!(ServiceSpec::parse(file, "seat").is_err());
    assert_eq!(DEVICE_CONSENT_SERVICES, ["devd"]);
}

#[test]
fn the_internal_right_late_files_is_kept_only_by_the_service_that_unpacks() {
    let file = "exec = \"/usr/bin/a\"\nuser = 844\nrights = [\"late_files\"]\n";
    let foreign = ServiceSpec::parse(file, "foreign").unwrap();
    assert_eq!(foreign.confinement.rights, 1 << 19);
    for other in ["launcher", "volumed", "updated", "a"] {
        assert!(ServiceSpec::parse(file, other).is_err(), "{other}");
    }
    assert_eq!(LATE_FILE_SERVICES, ["foreign"]);
}

#[test]
fn the_device_handle_goes_only_with_its_devices_and_only_to_driver_processes() {
    let with = |rights: &str, geraete: &str, name: &str| {
        ServiceSpec::parse(
            &format!("exec = \"/usr/bin/a\"\nuser = 855\n{rights}{geraete}"),
            name,
        )
    };
    let right = "rights = [\"device_handle\"]\n";
    let driver = with(right, "geraete = [\"1af4:1044\"]\n", "zufallsquelle").unwrap();
    assert_eq!(driver.confinement.rights, 1 << 17);
    assert_eq!(driver.confinement.devices, Some([0x1af4_1044, 0]));
    let two = with(
        right,
        "geraete = [\"1af4:1044\", \"8086:2723\"]\n",
        "zufallsquelle",
    );
    assert_eq!(
        two.unwrap().confinement.devices,
        Some([0x1af4_1044, 0x8086_2723])
    );
    // the right without devices, devices without the right, another service, bad ids
    assert!(with(right, "", "zufallsquelle").is_err());
    assert!(with("", "geraete = [\"1af4:1044\"]\n", "zufallsquelle").is_err());
    assert!(with(right, "geraete = [\"1af4:1044\"]\n", "a").is_err());
    for bad in ["1af4", "1af4:104", "0000:0000", "1af4:10g4", "x1af4:1044"] {
        assert!(with(right, &format!("geraete = [\"{bad}\"]\n"), "zufallsquelle").is_err());
    }
    let three = "geraete = [\"1af4:1044\", \"1af4:1044\", \"1af4:1044\"]\n";
    assert!(with(right, three, "zufallsquelle").is_err());
    assert_eq!(
        DEVICE_HANDLE_SERVICES,
        [
            "zufallsquelle",
            "netztreiber",
            "netztreiber-e610",
            "netztreiber-e610-b",
            "netztreiber-e1000",
            "usbtreiber",
            "netztreiber-rtl8139",
            "tontreiber",
            "netztreiber-vmxnet3",
            "netztreiber-igb",
            "anzeigetreiber",
            "netztreiber-rtl8168",
            "netztreiber-ixgbe",
            "usb4treiber",
            "wlantreiber",
            "usbtreiber-b",
            "npu-treiber"
        ]
    );
    let none = ServiceSpec::parse("exec = \"/usr/bin/a\"\n", "a").unwrap();
    assert_eq!(none.confinement.devices, None);
}

#[test]
fn the_syscall_profile_is_named_by_word_and_an_unknown_one_refuses_the_file() {
    let none = ServiceSpec::parse("exec = \"/usr/bin/a\"\n", "a").unwrap();
    assert_eq!(none.confinement.syscalls, None);
    let app = ServiceSpec::parse("exec = \"/usr/bin/a\"\nsyscalls = \"app\"\n", "a").unwrap();
    assert_eq!(
        app.confinement.syscalls,
        Some(ultar_sys::sysfilter::Profil::App)
    );
    for (word, profile) in [
        ("time", ultar_sys::sysfilter::Profil::Zeit),
        ("mount", ultar_sys::sysfilter::Profil::Einhaengen),
    ] {
        let file = format!("exec = \"/usr/bin/a\"\nsyscalls = \"{word}\"\n");
        let spec = ServiceSpec::parse(&file, "a").unwrap();
        assert_eq!(spec.confinement.syscalls, Some(profile), "{word}");
    }
    for wrong in ["alles", "App", "", "zeit", "set_time"] {
        let file = format!("exec = \"/usr/bin/a\"\nsyscalls = \"{wrong}\"\n");
        assert!(ServiceSpec::parse(&file, "a").is_err(), "{wrong}");
    }
}

#[test]
fn staying_root_on_linux_needs_a_user_of_its_own() {
    let file = "exec = \"/usr/bin/a\"\nroot_on_linux = true\n";
    assert!(ServiceSpec::parse(file, "a").is_err());
    let with_user = ServiceSpec::parse(&format!("{file}user = 848\n"), "a").unwrap();
    assert!(with_user.confinement.root_on_linux);
}

#[test]
fn only_a_harmless_service_can_be_given_to_another_service_to_switch() {
    let file = |more: &str| format!("exec = \"/usr/bin/a\"\n{more}");
    let good = file("user = 810\nmanual = true\nswitch = \"system.llmbus\"");
    let spec = ServiceSpec::parse(&good, "a").unwrap();
    assert_eq!(spec.life.switch.as_deref(), Some("system.llmbus"));
    assert_eq!(
        ServiceSpec::parse(&file("manual = true"), "a")
            .unwrap()
            .life
            .switch,
        None
    );
    let refused = [
        // an app, a wildcard or anything that is not one system service
        "user = 810\nmanual = true\nswitch = \"app.settings\"",
        "user = 810\nmanual = true\nswitch = \"system.*\"",
        "user = 810\nmanual = true\nswitch = \"system.\"",
        "user = 810\nmanual = true\nswitch = \"\"",
        // a service that starts by itself, runs as root or holds a kernel right
        "user = 810\nswitch = \"system.llmbus\"",
        "manual = true\nswitch = \"system.llmbus\"",
        "user = 810\nmanual = true\nrights = [\"net_admin\"]\nswitch = \"system.llmbus\"",
    ];
    for more in refused {
        assert!(ServiceSpec::parse(&file(more), "a").is_err(), "{more}");
    }
}

#[test]
fn only_a_service_that_may_sleep_has_triggers_and_only_known_ones() {
    use crate::wake::Trigger;
    let file = |more: &str| format!("exec = \"/usr/bin/a\"\n{more}");
    let good =
        file("manual = true\nrestart = \"on-failure\"\nwake = [\"call:ocr\"]\nidle_stop = 120");
    let spec = ServiceSpec::parse(&good, "a").unwrap();
    assert_eq!(spec.life.wake, vec![Trigger::Call("ocr".into())]);
    assert_eq!(spec.life.idle_stop, Some(120));
    // starts with the system and sleeps after its first quiet
    let boot = file("restart = \"on-failure\"\nwake = [\"call:ocr\"]\nidle_stop = 60");
    assert!(!ServiceSpec::parse(&boot, "a").unwrap().life.manual);
    let more = file(
        "manual = true\nrestart = \"on-failure\"\nwake = [\"topic:net.state\", \"path:/dev/video0\", \"timer:6h\"]",
    );
    assert_eq!(
        ServiceSpec::parse(&more, "a").unwrap().life.wake,
        vec![
            Trigger::Topic("net.state".into()),
            Trigger::Path("/dev/video0".into()),
            Trigger::Timer(std::time::Duration::from_secs(6 * 3600)),
        ]
    );
    // devices without a fixed name: every entry of the folder that begins so
    let sleeps = "manual = true\nrestart = \"on-failure\"\nwake = ";
    for path in ["/media/*", "/dev/ultar/hci*"] {
        let spec = ServiceSpec::parse(&file(&format!("{sleeps}[\"path:{path}\"]")), "a").unwrap();
        assert_eq!(spec.life.wake, vec![Trigger::Path(path.into())]);
    }
    let plain = ServiceSpec::parse(&file(""), "a").unwrap();
    assert!(plain.life.wake.is_empty() && plain.life.idle_stop.is_none());
    let refused = [
        // kept alive (the default, or said so): it cannot sleep
        "wake = [\"call:ocr\"]",
        "manual = true\nrestart = \"always\"\nwake = [\"call:ocr\"]",
        "idle_stop = 120",
        // kinds that do not exist, the service manager itself, bad names, silly times
        "manual = true\nrestart = \"on-failure\"\nwake = [\"signal:usr1\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"topic:Net State\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"path:dev/x\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"path:/dev/../etc\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"path:/media/*/x\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"path:/media/**\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"timer:5s\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"timer:10\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"timer:+1h\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"timer:400h\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"ocr\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"call:init\"]",
        "manual = true\nrestart = \"on-failure\"\nwake = [\"call:Ocr *\"]",
        "manual = true\nrestart = \"on-failure\"\nidle_stop = 1",
        "manual = true\nrestart = \"on-failure\"\nidle_stop = 1000000",
    ];
    for more in refused {
        assert!(ServiceSpec::parse(&file(more), "a").is_err(), "{more}");
    }
}

#[test]
fn the_id_window_bounds_set_id_and_is_checked() {
    let with =
        |w: &str| ServiceSpec::parse(&format!("exec = \"/usr/bin/a\"\nid_window = \"{w}\""), "a");
    assert_eq!(
        with("20000-50015").unwrap().confinement.id_window,
        Some(IdWindow {
            ids: (20000, 50015),
            cell_root: false,
            files: false
        })
    );
    for bad in ["50015-20000", "x-1", "1", "0-2147483648", ""] {
        assert!(with(bad).is_err(), "{bad}");
    }
    let none = ServiceSpec::parse("exec = \"/usr/bin/a\"", "a").unwrap();
    assert_eq!(none.confinement.id_window, None);
    // root only in a cell, and only beside a window
    let cell = |more: &str| ServiceSpec::parse(&format!("exec = \"/usr/bin/a\"\n{more}"), "a");
    let foreign = cell("id_window = \"65534-65534\"\nid_window_cell_root = true").unwrap();
    let root_only = foreign.confinement.id_window.unwrap();
    assert!(root_only.cell_root && !root_only.files);
    assert!(cell("id_window_cell_root = true").is_err());
    assert!(cell("id_window = \"20000-50015\"\nid_window_files = true")
        .unwrap()
        .confinement
        .id_window
        .is_some_and(|w| w.files));
    assert!(cell("id_window_files = true").is_err());
    // the launcher's rights over other users never reach root or a service id
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/services");
    let (specs, _) = load_dir(&[dir]);
    let launcher = specs.iter().find(|s| s.name == "launcher").unwrap();
    let (lo, hi) = launcher.confinement.id_window.unwrap().ids;
    assert!(lo >= 20000 && hi <= 50015, "{lo}-{hi}");
}

#[test]
fn the_network_is_named_an_or_aus_and_nothing_else() {
    let file = |line: &str| ServiceSpec::parse(&format!("exec = \"/usr/bin/a\"\n{line}"), "a");
    assert_eq!(file("").unwrap().confinement.netz, None);
    let read = |word: &str| file(&format!("netz = \"{word}\"\n"));
    assert_eq!(read("aus").unwrap().confinement.netz, Some(Netz::Aus));
    assert_eq!(read("an").unwrap().confinement.netz, Some(Netz::An));
    for wrong in ["Aus", "", "off", "nein", "lokal"] {
        assert!(read(wrong).is_err(), "{wrong}");
    }
    assert!(file("netz = false\n").is_err());
}
