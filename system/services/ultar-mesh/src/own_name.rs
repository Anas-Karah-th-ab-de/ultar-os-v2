//! The name this device has for the others: the one its person gave it (setting
//! `sharing.device_name`, asked for at the first start), followed while the service runs. Until
//! 2026-12-25 nobody read it, and on the others every computer was called "desktop". While the
//! settings do not answer, the name of the command line stays.

use crate::device;
use crate::node::{Effect, Node};
use crate::service::MeshService;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::{BusError, ErrorCode, RawEvent, Topic};
use ultar_svckit::Bus;

const KEY: &str = "sharing.device_name";
/// The settings service may be starting itself: how often it is asked and how long between.
const TRIES: u32 = 10;
const PAUSE: Duration = Duration::from_secs(2);
const CALL_TIME: Duration = Duration::from_secs(5);

/// The name, one for the channels and for the sign-in at the relay ([`crate::relay::Login`]).
#[derive(Clone, Debug, Default)]
pub struct OwnName(Arc<Mutex<String>>);

impl OwnName {
    /// The name now.
    pub fn get(&self) -> String {
        self.0
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |n| n.clone())
    }

    fn set(&self, name: &str) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = name.to_owned();
    }
}

impl<T: Into<String>> From<T> for OwnName {
    fn from(name: T) -> Self {
        Self(Arc::new(Mutex::new(name.into())))
    }
}

impl Node {
    /// The person calls this device `name` from now on; the devices linked now are told.
    pub fn rename(&mut self, name: &str) -> Vec<Effect> {
        let name = device::clean_name(name);
        if name == self.config.name {
            return Vec::new();
        }
        self.config.name = name;
        let linked = self.links.keys();
        let told = linked.map(|peer| Effect::Send(peer.clone(), self.hello()));
        told.chain([Effect::Changed]).collect()
    }
}

impl MeshService {
    fn call_it(&mut self, value: &SettingValue, bus: &Bus<'_, Self>) {
        let SettingValue::Text(name) = value else {
            return;
        };
        if name.trim().is_empty() {
            return;
        }
        if let Some(login) = &self.listen.relay {
            login.name.set(&device::clean_name(name));
        }
        let effects = self.runtime.node.rename(name);
        self.act(effects, bus);
    }

    /// Asks the settings for the name, on a helper thread.
    pub(crate) fn ask_name(&self, bus: &Bus<'_, Self>) {
        bus.later(|client| {
            let get = Get { key: KEY.into() };
            let mut value = None;
            for _ in 0..TRIES {
                match client.call(&get, CALL_TIME) {
                    Ok(reply) => {
                        value = reply.value;
                        break;
                    }
                    // the service is there and does not say it: asking again changes nothing
                    Err(BusError::Remote(code)) if code != ErrorCode::UnknownService => break,
                    Err(_) => std::thread::sleep(PAUSE),
                }
            }
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if let Some(value) = &value {
                    service.call_it(value, bus);
                }
            })
        });
    }

    /// `settings.changed`; `false`: another topic.
    pub(crate) fn name_event(&mut self, event: &RawEvent, bus: &Bus<'_, Self>) -> bool {
        if event.topic != Changed::TOPIC {
            return false;
        }
        if let Ok(change) = event.decode::<Changed>() {
            if change.key == KEY {
                self.call_it(&change.value, bus);
            }
        }
        true
    }
}
