//! Base simulation of the KM One (OFFEN-PLAN KM-1): the preset carries every planned part, the
//! profile comes out as a phone in mobile mode with the settings panels of the hardware, and the
//! part list keeps functions without a HAL class visible instead of hiding them.

use ultar_hal::mock::{
    km_one_dot_id, km_one_dot_name, KmOneBinding, MockBackend, KM_ONE_DOT_COLUMNS, KM_ONE_DOT_ROWS,
    KM_ONE_FIELD_KEYS, KM_ONE_MAIN_KEYS, KM_ONE_PARTS,
};
use ultar_hal::{capabilities_of, Backend, CameraFacing, DeviceClass, InputDeviceKind, SimState};
use ultar_profile::{
    choose_mode, detect, visible_panels, Capability, CapabilitySet, Edition, FormFactor,
    MemorySource, Mode, ModePreference, PanelId, SimdLevel,
};

#[test]
fn km_one_capabilities_cover_the_planned_hardware() {
    let km_one = MockBackend::km_one();
    let caps = capabilities_of(&km_one);
    let expected = CapabilitySet::all().missing_in(CapabilitySet::of(&[
        Capability::Keyboard,
        Capability::Pointer,
        Capability::ExternalDisplay,
        Capability::Tpm,
    ]));
    assert_eq!(caps.flags, expected);
    assert!(caps.flags.contains(Capability::Npu) && caps.flags.contains(Capability::Fingerprint));
    assert_eq!(caps.memory_mb, 8_192);
    assert_eq!(
        (caps.cpu.performance_cores, caps.cpu.efficiency_cores),
        (4, 4)
    );
    assert_eq!(caps.cpu.simd, SimdLevel::Neon);
    let display = caps.primary_display.unwrap();
    assert_eq!((display.width_px, display.height_px), (1080, 2400));
}

#[test]
fn km_one_is_a_phone_in_mobile_mode_with_its_panels() {
    let km_one = MockBackend::km_one();
    let caps = capabilities_of(&km_one);
    let source = MemorySource::new()
        .with_device_tree()
        .with_identity("KM One (simulation)", "ultar")
        .with_capabilities(caps);
    let profile = detect(&source);
    assert_eq!(profile.form_factor, FormFactor::Phone);
    assert_eq!(profile.edition, Edition::Phone);
    assert_eq!(
        choose_mode(&profile, &ModePreference::default()),
        Mode::Mobile
    );
    let panels = visible_panels(&caps);
    for panel in [
        PanelId::MobileNetwork,
        PanelId::Battery,
        PanelId::Wifi,
        PanelId::Fingerprint,
    ] {
        assert!(panels.contains(&panel), "{panel:?} missing");
    }
}

#[test]
fn km_one_keys_cameras_dots_sims_and_links() {
    let km_one = MockBackend::km_one();
    let keys: Vec<_> = km_one
        .input()
        .unwrap()
        .devices()
        .unwrap()
        .into_iter()
        .filter(|d| d.kind == InputDeviceKind::Buttons)
        .map(|d| d.name)
        .collect();
    assert_eq!(keys, [KM_ONE_MAIN_KEYS, KM_ONE_FIELD_KEYS]);

    let cameras = km_one.camera().unwrap().list().unwrap();
    assert_eq!(cameras.len(), 2);
    assert!(cameras.iter().all(|c| c.facing == CameraFacing::Back));
    assert_eq!(cameras.iter().filter(|c| c.has_torch).count(), 1);

    let lights = km_one.leds().unwrap().list().unwrap();
    assert_eq!(
        lights.len(),
        usize::from(KM_ONE_DOT_ROWS) * usize::from(KM_ONE_DOT_COLUMNS)
    );
    assert_eq!(lights.len(), 105);
    for (row, column) in [(1, 1), (4, 8), (7, 15)] {
        let id = km_one_dot_id(row, column).unwrap();
        let led = lights.iter().find(|l| l.id == id).unwrap();
        assert_eq!(led.name, km_one_dot_name(row, column));
        assert!(led.has_color);
    }
    assert_eq!(km_one_dot_id(8, 1), None);
    assert_eq!(km_one_dot_id(1, 16), None);

    let radio = km_one.radio().unwrap();
    assert_eq!(radio.sim_slots().unwrap(), 2);
    assert_eq!(radio.sim_state(0).unwrap(), SimState::Ready);
    assert_eq!(radio.sim_state(1).unwrap(), SimState::Absent);
    let names: Vec<_> = km_one
        .network()
        .unwrap()
        .interfaces()
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    for name in ["wlan0", "halow0", "rmnet0", "rmnet1"] {
        assert!(names.iter().any(|n| n == name), "{name} missing");
    }
}

#[test]
fn km_one_part_list_matches_the_backend() {
    let km_one = MockBackend::km_one();
    let mut ids: Vec<_> = KM_ONE_PARTS.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), KM_ONE_PARTS.len(), "part ids are unique");
    for part in KM_ONE_PARTS {
        if let KmOneBinding::Hal(class) = part.binding {
            assert!(km_one.provides(class), "{} needs {class:?}", part.id);
        }
    }
    assert!(!km_one.provides(DeviceClass::Tpm));
    let missing: Vec<_> = KM_ONE_PARTS
        .iter()
        .filter(|p| p.binding == KmOneBinding::NotInHal)
        .map(|p| p.id)
        .collect();
    assert_eq!(
        missing,
        ["16_antenna_base", "17_antenna_rod", "fn:lora", "fn:ntn"]
    );
}
