//! Vulkan-Geraet: Instanz, Geraet, eine Compute-Queue, Faehigkeiten.
//!
//! Vulkan wird zur Laufzeit geladen (`ash` mit `loaded` → dlopen `libvulkan.so.1`).
//! Geraetewahl: erste integrierte/diskrete Grafik; `ULTAR_VK_DEVICE=<index>` erzwingt ein Geraet.

use std::ffi::{c_char, CStr};
use std::sync::{Arc, Mutex, MutexGuard};

use ash::vk;

/// Fehler der Vulkan-Schicht (Text)
#[derive(Debug)]
pub struct VkError(pub String);
impl std::fmt::Display for VkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "vk: {}", self.0)
    }
}
impl std::error::Error for VkError {}
impl From<vk::Result> for VkError {
    fn from(r: vk::Result) -> Self {
        VkError(format!("{r:?}"))
    }
}
/// Ergebnis mit [`VkError`]
pub type VkResult<T> = Result<T, VkError>;

pub(crate) fn verr<T>(m: impl Into<String>) -> VkResult<T> {
    Err(VkError(m.into()))
}

/// Faehigkeiten des gewaehlten Geraets
#[derive(Clone, Debug)]
pub struct Info {
    /// Geraetename des Treibers
    pub name: String,
    /// Subgruppengroesse ohne Vorgabe
    pub subgroup_default: u32,
    /// kleinste waehlbare Subgruppengroesse
    pub subgroup_min: u32,
    /// groesste waehlbare Subgruppengroesse
    pub subgroup_max: u32,
    /// Nanosekunden je Zeitstempel-Tick
    pub timestamp_ns: f64,
    /// Ausrichtung fuer importierte Host-Zeiger (0 = Erweiterung fehlt)
    pub host_ptr_align: u64,
    /// maxBufferSize
    pub max_buffer: u64,
    /// maxMemoryAllocationSize
    pub max_alloc: u64,
    /// Eigenschaften je Speichertyp
    pub mem_types: Vec<vk::MemoryPropertyFlags>,
    /// 4×8-Bit-Integer-Skalarprodukt beschleunigt (DP4a)
    pub dot8: bool,
    /// maxComputeWorkGroupCount
    pub max_wg_count: [u32; 3],
}

/// Geteilter Besitz an Instanz und Geraet. Wird freigegeben, wenn der letzte Puffer/Kern/Recorder weg ist.
///
/// Jeder [`crate::Recorder`] hat einen eigenen Befehlspool (Vulkan verlangt fuer Pool und Befehlspuffer
/// externe Synchronisation – so kann kein zweiter Thread denselben Pool gleichzeitig benutzen).
pub struct Dev {
    // `entry` haelt libvulkan geladen, solange Instanz und Geraet leben
    _entry: ash::Entry,
    instance: ash::Instance,
    pub(crate) device: ash::Device,
    /// Die eine Compute-Queue; vkQueueSubmit und vkDeviceWaitIdle verlangen externe Synchronisation
    queue: Mutex<vk::Queue>,
    pub(crate) qfam: u32,
    pub(crate) host_mem: Option<ash::ext::external_memory_host::Device>,
    /// Faehigkeiten des Geraets
    pub info: Info,
}

impl Dev {
    /// Speichertyp aus `bits` mit allen `want`-Flags und ohne `avoid`-Flags
    pub fn mem_type(
        &self,
        bits: u32,
        want: vk::MemoryPropertyFlags,
        avoid: vk::MemoryPropertyFlags,
    ) -> Option<u32> {
        self.info
            .mem_types
            .iter()
            .enumerate()
            .find(|(i, f)| bits & (1 << i) != 0 && f.contains(want) && !f.intersects(avoid))
            .map(|(i, _)| i as u32)
    }

    /// Die Queue, gesperrt fuer die Dauer eines Aufrufs, der externe Synchronisation verlangt
    pub(crate) fn queue(&self) -> MutexGuard<'_, vk::Queue> {
        // eine Panik in einem anderen Thread laesst die Queue unveraendert (nur ein Griff) → weiter benutzen
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Wartet, bis das Geraet nichts mehr rechnet (Fehler werden ignoriert wie beim Freigeben)
    pub fn wait_idle(&self) {
        let _q = self.queue();
        // SAFETY: `device` ist gueltig, solange `self` lebt; vkDeviceWaitIdle verlangt externe
        // Synchronisation aller Queues des Geraets – die einzige Queue ist waehrend des Aufrufs gesperrt.
        unsafe {
            let _ = self.device.device_wait_idle();
        }
    }
}

impl Drop for Dev {
    fn drop(&mut self) {
        // SAFETY: letzter Besitzer (Arc, `&mut self`): kein Puffer, Kern, Fenster oder Recorder dieses
        // Geraets lebt noch, also gibt es keine Kinder-Objekte und keinen anderen Queue-Benutzer mehr.
        // Erst warten, dann Geraet und Instanz in umgekehrter Reihenfolge der Erzeugung freigeben.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// Einstieg: ein Geraet mit einer Compute-Queue.
#[derive(Clone)]
pub struct Ctx {
    /// Geteiltes Geraet (fuer Puffer und Kerne)
    pub dev: Arc<Dev>,
}

/// Ergebnis der Geraeteoeffnung (vor dem Befehlspool)
struct Opened {
    device: ash::Device,
    qfam: u32,
    host_ext: bool,
    info: Info,
}

/// Eigenschaften, die die Geraeteoeffnung abfragt
struct Props {
    name: String,
    base: vk::PhysicalDeviceProperties,
    subgroup_default: u32,
    subgroup_min: u32,
    subgroup_max: u32,
    max_buffer: u64,
    max_alloc: u64,
    host_ptr_align: u64,
    dot8_accel: bool,
}

impl Ctx {
    /// Laedt Vulkan, legt eine Instanz an (`app` = Anwendungsname fuer den Treiber) und oeffnet das Geraet.
    pub fn new(app: &CStr) -> VkResult<Ctx> {
        // SAFETY: laedt libvulkan.so.1 ueber dlopen; die Bibliothek bleibt in `Dev::_entry` geladen, solange
        // irgendein daraus erzeugtes Objekt lebt.
        let entry = unsafe { ash::Entry::load() }
            .map_err(|e| VkError(format!("libvulkan.so.1 laden: {e}")))?;
        let app = vk::ApplicationInfo::default()
            .application_name(app)
            .api_version(vk::API_VERSION_1_3);
        // SAFETY: die Erzeugungsstruktur zeigt nur auf `app`, das bis zum Ende des Aufrufs lebt.
        let instance = unsafe {
            entry.create_instance(
                &vk::InstanceCreateInfo::default().application_info(&app),
                None,
            )?
        };
        match Self::open_device(&instance) {
            Ok(o) => Self::finish(entry, instance, o),
            Err(e) => {
                // SAFETY: die Instanz hat keine Kinder (Geraeteoeffnung fehlgeschlagen) und wird nicht mehr benutzt.
                unsafe { instance.destroy_instance(None) };
                Err(e)
            }
        }
    }

    /// Queue zum geoeffneten Geraet
    fn finish(entry: ash::Entry, instance: ash::Instance, o: Opened) -> VkResult<Ctx> {
        let device = o.device;
        // SAFETY: Queue 0 der Familie `qfam` wurde beim Anlegen des Geraets verlangt.
        let queue = unsafe { device.get_device_queue(o.qfam, 0) };
        let host_mem = o
            .host_ext
            .then(|| ash::ext::external_memory_host::Device::new(&instance, &device));
        let dev = Dev {
            _entry: entry,
            instance,
            device,
            queue: Mutex::new(queue),
            qfam: o.qfam,
            host_mem,
            info: o.info,
        };
        Ok(Ctx { dev: Arc::new(dev) })
    }

    /// Faehigkeiten des Geraets
    pub fn info(&self) -> &Info {
        &self.dev.info
    }

    /// Wartet, bis das Geraet nichts mehr rechnet
    pub fn wait_idle(&self) {
        self.dev.wait_idle();
    }

    fn pick(instance: &ash::Instance) -> VkResult<vk::PhysicalDevice> {
        // SAFETY: gueltige Instanz.
        let pdevs = unsafe { instance.enumerate_physical_devices()? };
        if let Some(i) = std::env::var("ULTAR_VK_DEVICE")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
        {
            return pdevs
                .get(i)
                .copied()
                .ok_or_else(|| VkError(format!("Geraet {i} fehlt")));
        }
        pdevs
            .iter()
            .copied()
            .find(|&p| {
                // SAFETY: `p` stammt aus derselben Instanz.
                let t = unsafe { instance.get_physical_device_properties(p) }.device_type;
                t == vk::PhysicalDeviceType::INTEGRATED_GPU
                    || t == vk::PhysicalDeviceType::DISCRETE_GPU
            })
            .ok_or_else(|| VkError("keine Grafik gefunden".into()))
    }

    fn open_device(instance: &ash::Instance) -> VkResult<Opened> {
        let pdev = Self::pick(instance)?;
        // SAFETY: `pdev` stammt aus `instance`.
        let qfam = unsafe { instance.get_physical_device_queue_family_properties(pdev) }
            .iter()
            .position(|q| q.queue_flags.contains(vk::QueueFlags::COMPUTE))
            .ok_or_else(|| VkError("keine Compute-Queue".into()))? as u32;
        // SAFETY: `pdev` stammt aus `instance`.
        let exts = unsafe { instance.enumerate_device_extension_properties(pdev)? };
        let has_ext = |n: &CStr| {
            exts.iter()
                .any(|e| e.extension_name_as_c_str().is_ok_and(|x| x == n))
        };
        let host_ext = has_ext(ash::ext::external_memory_host::NAME);
        let props = Self::props(instance, pdev, host_ext);
        let (enabled, dot_feature) = Self::features(instance, pdev, &props.name)?;
        let device = Self::create_device(instance, pdev, qfam, host_ext, enabled)?;
        // SAFETY: `pdev` stammt aus `instance`.
        let mp = unsafe { instance.get_physical_device_memory_properties(pdev) };
        let mem_types = mp.memory_types[..mp.memory_type_count as usize]
            .iter()
            .map(|t| t.property_flags)
            .collect();
        let info = Info {
            name: props.name,
            subgroup_default: props.subgroup_default,
            subgroup_min: props.subgroup_min,
            subgroup_max: props.subgroup_max,
            timestamp_ns: props.base.limits.timestamp_period as f64,
            host_ptr_align: props.host_ptr_align,
            max_buffer: props.max_buffer,
            max_alloc: props.max_alloc,
            mem_types,
            dot8: props.dot8_accel && dot_feature,
            max_wg_count: props.base.limits.max_compute_work_group_count,
        };
        Ok(Opened {
            device,
            qfam,
            host_ext,
            info,
        })
    }

    /// Eigenschaften (Vulkan 1.1/1.3, Host-Import) des Geraets
    fn props(instance: &ash::Instance, pdev: vk::PhysicalDevice, host_ext: bool) -> Props {
        // SAFETY: `pdev` stammt aus `instance`.
        let base = unsafe { instance.get_physical_device_properties(pdev) };
        let name = base
            .device_name_as_c_str()
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut p11 = vk::PhysicalDeviceVulkan11Properties::default();
        let mut p13 = vk::PhysicalDeviceVulkan13Properties::default();
        let mut phost = vk::PhysicalDeviceExternalMemoryHostPropertiesEXT::default();
        {
            let mut p2 = vk::PhysicalDeviceProperties2::default()
                .push_next(&mut p11)
                .push_next(&mut p13);
            if host_ext {
                p2 = p2.push_next(&mut phost);
            }
            // SAFETY: die pNext-Kette zeigt auf die drei lokalen Strukturen, die den Aufruf ueberleben;
            // die Host-Struktur haengt nur daran, wenn das Geraet die Erweiterung meldet.
            unsafe { instance.get_physical_device_properties2(pdev, &mut p2) };
        }
        Props {
            name,
            base,
            subgroup_default: p11.subgroup_size,
            subgroup_min: p13.min_subgroup_size,
            subgroup_max: p13.max_subgroup_size,
            max_buffer: p13.max_buffer_size,
            max_alloc: p11.max_memory_allocation_size,
            host_ptr_align: if host_ext {
                phost.min_imported_host_pointer_alignment
            } else {
                0
            },
            dot8_accel: p13.integer_dot_product4x8_bit_packed_signed_accelerated == vk::TRUE,
        }
    }

    /// Prueft die noetigen Merkmale; liefert die optional einzuschaltenden und ob das Integer-Skalarprodukt da ist
    fn features(
        instance: &ash::Instance,
        pdev: vk::PhysicalDevice,
        name: &str,
    ) -> VkResult<(Optional, bool)> {
        let mut f11 = vk::PhysicalDeviceVulkan11Features::default();
        let mut f12 = vk::PhysicalDeviceVulkan12Features::default();
        let mut f13 = vk::PhysicalDeviceVulkan13Features::default();
        let base = {
            let mut f2 = vk::PhysicalDeviceFeatures2::default()
                .push_next(&mut f11)
                .push_next(&mut f12)
                .push_next(&mut f13);
            // SAFETY: die pNext-Kette zeigt auf drei lokale Strukturen, die den Aufruf ueberleben.
            unsafe { instance.get_physical_device_features2(pdev, &mut f2) };
            f2.features
        };
        let need = [
            ("bufferDeviceAddress", f12.buffer_device_address),
            ("storageBuffer16BitAccess", f11.storage_buffer16_bit_access),
            ("storageBuffer8BitAccess", f12.storage_buffer8_bit_access),
            ("shaderInt8", f12.shader_int8),
            ("shaderFloat16", f12.shader_float16),
            ("scalarBlockLayout", f12.scalar_block_layout),
            ("subgroupSizeControl", f13.subgroup_size_control),
            ("computeFullSubgroups", f13.compute_full_subgroups),
            ("shaderInt64", base.shader_int64),
            ("shaderInt16", base.shader_int16),
        ];
        if let Some((n, _)) = need.iter().find(|(_, v)| *v != vk::TRUE) {
            return verr(format!("{name}: Merkmal {n} fehlt"));
        }
        let dot_feature = f13.shader_integer_dot_product == vk::TRUE;
        let opt = Optional {
            timeline_semaphore: f12.timeline_semaphore == vk::TRUE,
            host_query_reset: f12.host_query_reset == vk::TRUE,
            synchronization2: f13.synchronization2 == vk::TRUE,
            dot_product: dot_feature,
        };
        Ok((opt, dot_feature))
    }

    fn create_device(
        instance: &ash::Instance,
        pdev: vk::PhysicalDevice,
        qfam: u32,
        host_ext: bool,
        opt: Optional,
    ) -> VkResult<ash::Device> {
        let mut e11 =
            vk::PhysicalDeviceVulkan11Features::default().storage_buffer16_bit_access(true);
        let mut e12 = vk::PhysicalDeviceVulkan12Features::default()
            .buffer_device_address(true)
            .storage_buffer8_bit_access(true)
            .shader_int8(true)
            .shader_float16(true)
            .scalar_block_layout(true)
            .timeline_semaphore(opt.timeline_semaphore)
            .host_query_reset(opt.host_query_reset);
        let mut e13 = vk::PhysicalDeviceVulkan13Features::default()
            .subgroup_size_control(true)
            .compute_full_subgroups(true)
            .synchronization2(opt.synchronization2)
            .shader_integer_dot_product(opt.dot_product);
        let ef = vk::PhysicalDeviceFeatures::default()
            .shader_int64(true)
            .shader_int16(true);
        let prio = [1.0f32];
        let qci = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(qfam)
            .queue_priorities(&prio)];
        let ext_names: Vec<*const c_char> = if host_ext {
            vec![ash::ext::external_memory_host::NAME.as_ptr()]
        } else {
            vec![]
        };
        let dci = vk::DeviceCreateInfo::default()
            .queue_create_infos(&qci)
            .enabled_extension_names(&ext_names)
            .enabled_features(&ef)
            .push_next(&mut e11)
            .push_next(&mut e12)
            .push_next(&mut e13);
        // SAFETY: alle Zeiger der Erzeugungsstruktur (Queues, Prioritaeten, Erweiterungsnamen als 'static-
        // Zeichenketten, Merkmalskette) zeigen auf lokale Werte, die den Aufruf ueberleben; die
        // eingeschalteten Merkmale wurden vorher als vorhanden geprueft.
        Ok(unsafe { instance.create_device(pdev, &dci, None)? })
    }
}

/// Merkmale, die nur eingeschaltet werden, wenn das Geraet sie hat
#[derive(Clone, Copy)]
struct Optional {
    timeline_semaphore: bool,
    host_query_reset: bool,
    synchronization2: bool,
    dot_product: bool,
}
