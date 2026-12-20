//! Base simulation of the KM One phone (OFFEN-PLAN KM-1, device sheet `devices/km-one/hardware.md`).
//!
//! The KM One is in development: the outer shape exists only as a concept model (KM One engineering
//! pack, every part `CONCEPT_PLACEHOLDER`), the electronics are planned, not chosen. This module
//! therefore has two parts:
//!
//! * [`KM_ONE_PARTS`] – every part of the concept model and every planned function, each with the
//!   HAL class that stands for it in the simulation ([`KmOneBinding`]) and where its data comes from
//!   ([`KmOneSource`]). Functions without a HAL class (LoRa, satellite messages, the telescopic
//!   antenna) are listed as [`KmOneBinding::NotInHal`] instead of being hidden.
//! * [`MockBackend::km_one`] – a mock backend with all of it, so services and the phone shell can be
//!   prepared for the device before a board exists.
//!
//! Values marked as assumption in [`KM_ONE_ASSUMED`] are placeholders until the ODM delivers data.

use super::{MockBackend, MockPower};
use crate::audio::{AudioDirection, AudioEndpointKind};
use crate::backend::{DeviceClass, SystemSummary};
use crate::camera::{CameraFacing, CameraFormat};
use crate::connectivity::InterfaceKind;
use crate::display::DisplayMode;
use crate::input::InputDeviceKind;
use crate::radio::{AccessTechnology, SignalStrength, SimState};
use crate::sensors::SensorKind;
use crate::types::{LedId, PixelFormat, Size};
use ultar_profile::{Capability, CapabilitySet, CpuTopology, SimdLevel};

mod parts;

pub use parts::{KmOneBinding, KmOnePart, KmOneSource, KM_ONE_ASSUMED, KM_ONE_PARTS};

/// Columns of the rear dot display.
pub const KM_ONE_DOT_COLUMNS: u8 = 15;
/// Rows of the rear dot display.
pub const KM_ONE_DOT_ROWS: u8 = 7;
/// Name of the input device with power (fingerprint) and volume keys.
pub const KM_ONE_MAIN_KEYS: &str = "km-one-keys";
/// Name of the input device with the SOS key and the free KM key.
pub const KM_ONE_FIELD_KEYS: &str = "km-one-sos-km";

const CAMERA_FORMATS: [CameraFormat; 3] = [
    CameraFormat {
        size: Size::new(640, 480),
        format: PixelFormat::Yuyv,
        frames_per_second: 30,
    },
    CameraFormat {
        size: Size::new(1920, 1080),
        format: PixelFormat::Mjpeg,
        frames_per_second: 30,
    },
    CameraFormat {
        size: Size::new(3840, 2160),
        format: PixelFormat::Mjpeg,
        frames_per_second: 30,
    },
];

/// Name of the light at a place of the dot display (row and column count from 1).
pub fn km_one_dot_name(row: u8, column: u8) -> String {
    format!("dot-r{row}-c{column}")
}

/// Ids of the dot display row by row, as [`MockBackend::km_one`] creates them (`None` outside).
pub fn km_one_dot_id(row: u8, column: u8) -> Option<LedId> {
    if row == 0 || column == 0 || row > KM_ONE_DOT_ROWS || column > KM_ONE_DOT_COLUMNS {
        return None;
    }
    Some(LedId(
        u32::from(row - 1) * u32::from(KM_ONE_DOT_COLUMNS) + u32::from(column - 1),
    ))
}

impl MockBackend {
    /// The KM One as planned: every HAL class except the TPM, two rear cameras with torch, the
    /// 15 x 7 rear dot display as coloured lights, power and volume keys plus SOS and KM key,
    /// dual SIM on 5G, Wi-Fi, Wi-Fi HaLow, Bluetooth, satellite positioning, replaceable battery,
    /// fingerprint and NPU. LoRa, satellite messages and the telescopic antenna have no HAL class
    /// yet (see [`KM_ONE_PARTS`]). Assumed values: [`KM_ONE_ASSUMED`].
    pub fn km_one() -> Self {
        let classes: Vec<DeviceClass> = DeviceClass::ALL
            .into_iter()
            .filter(|class| *class != DeviceClass::Tpm)
            .collect();
        let phone = MockBackend::with_classes("mock-km-one", &classes);
        phone.set_system(SystemSummary {
            cpu: CpuTopology {
                performance_cores: 4,
                efficiency_cores: 4,
                simd: SimdLevel::Neon,
            },
            memory_mb: 8_192,
            extra: CapabilitySet::of(&[Capability::Fingerprint, Capability::Npu]),
        });
        phone.ui.display.plug(
            "DSI-1",
            true,
            Size::new(70, 155),
            &[DisplayMode::new(1080, 2400, 60)],
        );
        phone.ui.renderer.set_gpu(true);
        phone.add_km_one_ui();
        phone.add_km_one_base_and_links();
        phone
    }

    /// Keys, touch, audio, cameras, the dot display and the sensors of the KM One.
    fn add_km_one_ui(&self) {
        let phone = self;
        let input = &phone.ui.input;
        input.add_device(InputDeviceKind::Touchscreen, "km-one-touch", true);
        input.add_device(InputDeviceKind::Buttons, KM_ONE_MAIN_KEYS, true);
        input.add_device(InputDeviceKind::Buttons, KM_ONE_FIELD_KEYS, true);
        let audio = &phone.ui.audio;
        audio.add_endpoint(AudioEndpointKind::Speaker, AudioDirection::Output);
        audio.add_endpoint(AudioEndpointKind::Earpiece, AudioDirection::Output);
        audio.add_endpoint(AudioEndpointKind::Microphone, AudioDirection::Input);
        audio.add_endpoint(AudioEndpointKind::Microphone, AudioDirection::Input);
        let camera = &phone.ui.camera;
        camera.add_camera(CameraFacing::Back, true, &CAMERA_FORMATS);
        camera.add_camera(CameraFacing::Back, false, &CAMERA_FORMATS[..2]);
        for row in 1..=KM_ONE_DOT_ROWS {
            for column in 1..=KM_ONE_DOT_COLUMNS {
                phone.ui.leds.add_led(&km_one_dot_name(row, column), true);
            }
        }
        let sensors = &phone.base.sensors;
        sensors.add_sensor(SensorKind::Accelerometer, "km-one-accel", [0.0, 9.81, 0.0]);
        sensors.add_sensor(SensorKind::Gyroscope, "km-one-gyro", [0.0; 3]);
        sensors.add_sensor(SensorKind::Magnetometer, "km-one-mag", [22.0, -5.0, 40.0]);
        sensors.add_sensor(SensorKind::Light, "km-one-light", [320.0, 0.0, 0.0]);
        sensors.add_sensor(SensorKind::Proximity, "km-one-proximity", [5.0, 0.0, 0.0]);
        sensors.add_sensor(SensorKind::Pressure, "km-one-pressure", [1_013.0, 0.0, 0.0]);
    }

    /// Battery, temperatures, storage, dual SIM and network interfaces of the KM One.
    fn add_km_one_base_and_links(&self) {
        let phone = self;
        let power = &phone.base.power;
        power.set_battery(Some(MockPower::discharging_battery(80)));
        power.set_zone("battery", 29_000, Some(60_000));
        power.set_zone("soc", 41_000, Some(95_000));
        let storage = &phone.base.storage;
        storage.add_device("sda", 4_096, 512, false);
        storage.add_device("mmcblk1", 512, 2_048, false);
        let radio = &phone.links.radio;
        radio.set_sims(&[SimState::Ready, SimState::Absent]);
        radio.set_signal(Some(SignalStrength {
            dbm: -98,
            technology: AccessTechnology::Nr,
        }));
        let network = &phone.links.network;
        network.add_interface("lo", InterfaceKind::Loopback);
        network.add_interface("wlan0", InterfaceKind::Wifi);
        network.add_interface("halow0", InterfaceKind::Wifi);
        network.add_interface("rmnet0", InterfaceKind::Cellular);
        network.add_interface("rmnet1", InterfaceKind::Cellular);
    }
}
