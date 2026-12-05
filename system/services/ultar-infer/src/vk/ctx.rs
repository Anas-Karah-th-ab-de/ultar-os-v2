//! Vulkan-Geraet: Instanz, Geraet, eine Compute-Queue, Faehigkeiten.
//!
//! Vulkan wird zur Laufzeit geladen (`ash` mit `loaded` → dlopen `libvulkan.so.1`).
//! Geraetewahl: erste integrierte/diskrete Grafik; `ULTAR_VK_DEVICE=<index>` erzwingt ein Geraet.

use std::ffi::{c_char, CStr};
use std::sync::Arc;

use ash::vk;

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
pub type VkResult<T> = Result<T, VkError>;

pub(crate) fn verr<T>(m: impl Into<String>) -> VkResult<T> {
    Err(VkError(m.into()))
}

/// Faehigkeiten des gewaehlten Geraets
#[derive(Clone, Debug)]
pub struct Info {
    pub name: String,
    pub subgroup_default: u32,
    pub subgroup_min: u32,
    pub subgroup_max: u32,
    /// Nanosekunden je Zeitstempel-Tick
    pub timestamp_ns: f64,
    /// Ausrichtung fuer importierte Host-Zeiger (0 = Erweiterung fehlt)
    pub host_ptr_align: u64,
    pub max_buffer: u64,
    pub max_alloc: u64,
    pub mem_types: Vec<vk::MemoryPropertyFlags>,
    /// 4×8-Bit-Integer-Skalarprodukt beschleunigt (DP4a)
    pub dot8: bool,
    pub max_wg_count: [u32; 3],
}

/// Geteilter Besitz an Instanz, Geraet und Befehlspool. Wird freigegeben, wenn der letzte
/// Puffer/Kern/Recorder weg ist.
pub struct Dev {
    pub entry: ash::Entry,
    pub instance: ash::Instance,
    pub pdev: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub qfam: u32,
    pub cmd_pool: vk::CommandPool,
    pub host_mem: Option<ash::ext::external_memory_host::Device>,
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
}

impl Drop for Dev {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_command_pool(self.cmd_pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// Einstieg: ein Geraet mit einer Compute-Queue.
pub struct Ctx {
    pub dev: Arc<Dev>,
}

impl Ctx {
    pub fn new() -> VkResult<Ctx> {
        let entry = unsafe { ash::Entry::load() }
            .map_err(|e| VkError(format!("libvulkan.so.1 laden: {e}")))?;
        let app = vk::ApplicationInfo::default()
            .application_name(c"ultar-infer")
            .api_version(vk::API_VERSION_1_3);
        let instance = unsafe {
            entry.create_instance(
                &vk::InstanceCreateInfo::default().application_info(&app),
                None,
            )?
        };
        match Self::open_device(&instance) {
            Ok((pdev, device, qfam, host_ext, info)) => {
                let queue = unsafe { device.get_device_queue(qfam, 0) };
                let pool_ci = vk::CommandPoolCreateInfo::default()
                    .queue_family_index(qfam)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
                let cmd_pool = unsafe { device.create_command_pool(&pool_ci, None)? };
                let host_mem = host_ext
                    .then(|| ash::ext::external_memory_host::Device::new(&instance, &device));
                let dev = Dev {
                    entry,
                    instance,
                    pdev,
                    device,
                    queue,
                    qfam,
                    cmd_pool,
                    host_mem,
                    info,
                };
                Ok(Ctx { dev: Arc::new(dev) })
            }
            Err(e) => {
                unsafe { instance.destroy_instance(None) };
                Err(e)
            }
        }
    }

    pub fn info(&self) -> &Info {
        &self.dev.info
    }

    fn pick(instance: &ash::Instance) -> VkResult<vk::PhysicalDevice> {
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
                let t = unsafe { instance.get_physical_device_properties(p) }.device_type;
                t == vk::PhysicalDeviceType::INTEGRATED_GPU
                    || t == vk::PhysicalDeviceType::DISCRETE_GPU
            })
            .ok_or_else(|| VkError("keine Grafik gefunden".into()))
    }

    #[allow(clippy::type_complexity)]
    fn open_device(
        instance: &ash::Instance,
    ) -> VkResult<(vk::PhysicalDevice, ash::Device, u32, bool, Info)> {
        let pdev = Self::pick(instance)?;
        let props = unsafe { instance.get_physical_device_properties(pdev) };
        let name = unsafe { CStr::from_ptr(props.device_name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let qfam = unsafe { instance.get_physical_device_queue_family_properties(pdev) }
            .iter()
            .position(|q| q.queue_flags.contains(vk::QueueFlags::COMPUTE))
            .ok_or_else(|| VkError("keine Compute-Queue".into()))? as u32;
        let exts = unsafe { instance.enumerate_device_extension_properties(pdev)? };
        let has_ext = |n: &CStr| {
            exts.iter()
                .any(|e| unsafe { CStr::from_ptr(e.extension_name.as_ptr()) } == n)
        };
        let host_ext = has_ext(ash::ext::external_memory_host::NAME);

        // Eigenschaften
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
            unsafe { instance.get_physical_device_properties2(pdev, &mut p2) };
        }
        let dot8 = p13.integer_dot_product4x8_bit_packed_signed_accelerated == vk::TRUE;

        // Merkmale pruefen
        let mut f11 = vk::PhysicalDeviceVulkan11Features::default();
        let mut f12 = vk::PhysicalDeviceVulkan12Features::default();
        let mut f13 = vk::PhysicalDeviceVulkan13Features::default();
        let base = {
            let mut f2 = vk::PhysicalDeviceFeatures2::default()
                .push_next(&mut f11)
                .push_next(&mut f12)
                .push_next(&mut f13);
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

        let mut e11 =
            vk::PhysicalDeviceVulkan11Features::default().storage_buffer16_bit_access(true);
        let mut e12 = vk::PhysicalDeviceVulkan12Features::default()
            .buffer_device_address(true)
            .storage_buffer8_bit_access(true)
            .shader_int8(true)
            .shader_float16(true)
            .scalar_block_layout(true)
            .timeline_semaphore(f12.timeline_semaphore == vk::TRUE)
            .host_query_reset(f12.host_query_reset == vk::TRUE);
        let mut e13 = vk::PhysicalDeviceVulkan13Features::default()
            .subgroup_size_control(true)
            .compute_full_subgroups(true)
            .synchronization2(f13.synchronization2 == vk::TRUE)
            .shader_integer_dot_product(dot_feature);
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
        let device = unsafe { instance.create_device(pdev, &dci, None)? };

        let mp = unsafe { instance.get_physical_device_memory_properties(pdev) };
        let mem_types = mp.memory_types[..mp.memory_type_count as usize]
            .iter()
            .map(|t| t.property_flags)
            .collect();
        let info = Info {
            name,
            subgroup_default: p11.subgroup_size,
            subgroup_min: p13.min_subgroup_size,
            subgroup_max: p13.max_subgroup_size,
            timestamp_ns: props.limits.timestamp_period as f64,
            host_ptr_align: if host_ext {
                phost.min_imported_host_pointer_alignment
            } else {
                0
            },
            max_buffer: p13.max_buffer_size,
            max_alloc: p11.max_memory_allocation_size,
            mem_types,
            dot8: dot8 && dot_feature,
            max_wg_count: props.limits.max_compute_work_group_count,
        };
        Ok((pdev, device, qfam, host_ext, info))
    }
}
