//! Part list of the KM One: every part of the concept model and every planned function, with the
//! HAL class that stands for it in the simulation and where its data comes from.

use crate::backend::DeviceClass;
use ultar_profile::Capability;

/// Where a value of the simulation comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KmOneSource {
    /// Stated on the product page `code-craft.tech/km-one` as planned.
    ProductPage,
    /// Only in the concept model (engineering pack, `CONCEPT_PLACEHOLDER`).
    ConceptModel,
    /// Published data of the planned chip (Qualcomm QCM6490), not yet a chosen ODM board.
    PlannedChip,
    /// Chosen for the simulation only; must be replaced by ODM data.
    Assumption,
}

/// How a part appears in the simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KmOneBinding {
    /// Reached through this HAL class.
    Hal(DeviceClass),
    /// Reported as an extra capability (no trait), for example fingerprint or NPU.
    Extra(Capability),
    /// Mechanical only, nothing for the system to drive.
    Mechanical,
    /// A function the HAL has no class for yet; needs a contract before a driver can exist.
    NotInHal,
}

/// One part or function of the KM One.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KmOnePart {
    /// Id of the concept model (`docs/parts-catalog.json`) or `fn:<name>` for a function without a model part.
    pub id: &'static str,
    /// What it is.
    pub name: &'static str,
    /// How it is simulated.
    pub binding: KmOneBinding,
    /// Where the data comes from.
    pub source: KmOneSource,
}

const fn part(
    id: &'static str,
    name: &'static str,
    binding: KmOneBinding,
    source: KmOneSource,
) -> KmOnePart {
    KmOnePart {
        id,
        name,
        binding,
        source,
    }
}

use KmOneBinding::{Extra, Hal, Mechanical, NotInHal};
use KmOneSource::{Assumption, ConceptModel, PlannedChip, ProductPage};

/// Every part of the concept model (the 105 dot LEDs as one entry) and every planned function.
pub const KM_ONE_PARTS: &[KmOnePart] = &[
    part("01_main_chassis", "Chassis", Mechanical, ConceptModel),
    part("02_front_glass", "Front glass", Mechanical, ConceptModel),
    part(
        "03_display_panel",
        "AMOLED display panel with touch",
        Hal(DeviceClass::Display),
        ConceptModel,
    ),
    part(
        "04_rear_cover",
        "Screwed, removable rear cover",
        Mechanical,
        ProductPage,
    ),
    part(
        "05_corner_bumper",
        "Four rubber corner bumpers",
        Mechanical,
        ProductPage,
    ),
    part(
        "06_camera_island",
        "Camera island",
        Mechanical,
        ConceptModel,
    ),
    part(
        "07_camera_lens_1",
        "Main camera 50 MP with stabiliser",
        Hal(DeviceClass::Camera),
        ProductPage,
    ),
    part(
        "07_camera_lens_2",
        "Ultra-wide camera",
        Hal(DeviceClass::Camera),
        ProductPage,
    ),
    part(
        "08_camera_flash",
        "Flash / torch",
        Hal(DeviceClass::Camera),
        ConceptModel,
    ),
    part(
        "09_dot_display_window",
        "Window of the rear dot display",
        Mechanical,
        ConceptModel,
    ),
    part(
        "10_dot_led",
        "Rear dot display 15 x 7",
        Hal(DeviceClass::Leds),
        ProductPage,
    ),
    part(
        "11_mainboard_envelope",
        "Main board",
        Mechanical,
        ConceptModel,
    ),
    part(
        "12_soc_package_placeholder",
        "Qualcomm QCM6490 (CPU, GPU)",
        Hal(DeviceClass::Renderer),
        ProductPage,
    ),
    part(
        "fn:npu",
        "NPU for on-device AI (about 12 TOPS)",
        Extra(Capability::Npu),
        ProductPage,
    ),
    part(
        "13_battery_envelope",
        "Replaceable battery",
        Hal(DeviceClass::Power),
        ProductPage,
    ),
    part(
        "14_button_volume_up",
        "Volume up",
        Hal(DeviceClass::Input),
        ProductPage,
    ),
    part(
        "14_button_volume_down",
        "Volume down",
        Hal(DeviceClass::Input),
        ProductPage,
    ),
    part(
        "14_button_power_fingerprint",
        "Power key with fingerprint",
        Hal(DeviceClass::Input),
        ProductPage,
    ),
    part(
        "fn:fingerprint",
        "Fingerprint reader in the power key",
        Extra(Capability::Fingerprint),
        ProductPage,
    ),
    part(
        "14_button_km_key",
        "KM key (free to assign)",
        Hal(DeviceClass::Input),
        ProductPage,
    ),
    part(
        "14_button_sos_key",
        "SOS key (recessed)",
        Hal(DeviceClass::Input),
        ProductPage,
    ),
    part(
        "15_usb_c_port",
        "USB-C, sealed",
        Hal(DeviceClass::Power),
        ProductPage,
    ),
    part(
        "16_antenna_base",
        "Socket for an external antenna",
        NotInHal,
        ProductPage,
    ),
    part(
        "17_antenna_rod",
        "Telescopic antenna",
        NotInHal,
        ProductPage,
    ),
    part("18_antenna_tip", "Antenna tip", Mechanical, ConceptModel),
    part(
        "19_sim_microSD_tray",
        "Tray for 2 SIM cards and microSD",
        Hal(DeviceClass::Radio),
        ProductPage,
    ),
    part("20_brand_plate", "Logo plate", Mechanical, ProductPage),
    part(
        "fn:touch",
        "Touch screen",
        Hal(DeviceClass::Input),
        ProductPage,
    ),
    part(
        "fn:modem",
        "5G / LTE modem incl. LTE-450 (being checked), HPUE",
        Hal(DeviceClass::Radio),
        ProductPage,
    ),
    part("fn:wifi", "Wi-Fi", Hal(DeviceClass::Wifi), PlannedChip),
    part(
        "fn:halow",
        "Wi-Fi HaLow",
        Hal(DeviceClass::Network),
        ProductPage,
    ),
    part(
        "fn:bluetooth",
        "Bluetooth",
        Hal(DeviceClass::Bluetooth),
        PlannedChip,
    ),
    part(
        "fn:gnss",
        "Satellite positioning",
        Hal(DeviceClass::Gnss),
        PlannedChip,
    ),
    part(
        "fn:lora",
        "LoRa: messages, position and SOS without cellular",
        NotInHal,
        ProductPage,
    ),
    part(
        "fn:ntn",
        "Satellite SOS and short messages (NTN)",
        NotInHal,
        ProductPage,
    ),
    part(
        "fn:audio",
        "Loud speaker, earpiece, microphones",
        Hal(DeviceClass::Audio),
        ProductPage,
    ),
    part(
        "fn:sensors",
        "Motion, light and proximity sensors",
        Hal(DeviceClass::Sensors),
        Assumption,
    ),
    part(
        "fn:haptics",
        "Vibration motor",
        Hal(DeviceClass::Haptics),
        Assumption,
    ),
    part(
        "fn:storage",
        "Internal storage and microSD",
        Hal(DeviceClass::Storage),
        ProductPage,
    ),
    part(
        "fn:dock",
        "Charging contacts for car and desk holder",
        Hal(DeviceClass::Power),
        ProductPage,
    ),
];

/// Values of the simulation that are assumptions, as `(what, value)`. Replace with ODM data.
pub const KM_ONE_ASSUMED: &[(&str, &str)] = &[
    ("display", "1080 x 2400 px, 70 x 155 mm, 60 Hz"),
    ("memory", "8192 MB"),
    ("storage", "small zero-filled stand-ins for UFS and microSD"),
    (
        "cpu",
        "4 performance + 4 efficiency cores (QCM6490: 1+3 Cortex-A78, 4 Cortex-A55)",
    ),
    (
        "front camera",
        "none in the concept model, so none simulated",
    ),
    (
        "sensors",
        "accelerometer, gyroscope, magnetometer, light, proximity, pressure",
    ),
    ("battery", "capacity unknown, starts at 80 % discharging"),
];
