//! Rechenkerne (Compute-Pipelines) aus SPIR-V.
//!
//! Spezialisierungskonstante 0 ist immer die Arbeitsgruppengroesse (`local_size_x_id = 0`),
//! weitere Konstanten 1.. kommen aus `spec`. Die Subgruppengroesse wird fest verlangt
//! (`requiredSubgroupSize`, volle Subgruppen).

use std::sync::Arc;

use ash::vk;

use crate::ctx::{verr, Dev, VkError, VkResult};

/// Pipeline + Layout; wird freigegeben, wenn der letzte Besitzer (Kern oder Recorder) weg ist
pub(crate) struct RawKernel {
    pub(crate) dev: Arc<Dev>,
    pub(crate) pipeline: vk::Pipeline,
    pub(crate) layout: vk::PipelineLayout,
}

impl Drop for RawKernel {
    fn drop(&mut self) {
        // SAFETY: letzter Besitzer; ein Recorder, der den Kern aufgezeichnet hat, haelt selbst einen
        // Verweis und gibt ihn erst nach dem Warten auf seine Fence frei.
        unsafe {
            self.dev.device.destroy_pipeline(self.pipeline, None);
            self.dev.device.destroy_pipeline_layout(self.layout, None);
        }
    }
}

/// Ein Rechenkern (Compute-Pipeline mit Push-Konstanten, ohne Deskriptorsaetze)
pub struct Kernel {
    pub(crate) raw: Arc<RawKernel>,
    /// Bytes Push-Konstanten
    pub push_size: u32,
    /// Threads je Arbeitsgruppe
    pub local: u32,
    /// Feste Subgruppengroesse (0 = Treiberwahl)
    pub subgroup: u32,
    /// Name (fuer Meldungen)
    pub name: String,
}

/// Spezialisierungsdaten: Arbeitsgruppengroesse, dann `spec` (je 4 Bytes, native Bytefolge)
fn spec_data(local: u32, spec: &[u32]) -> (Vec<u8>, Vec<vk::SpecializationMapEntry>) {
    let mut data: Vec<u32> = vec![local];
    data.extend_from_slice(spec);
    let entries = (0..data.len())
        .map(|i| vk::SpecializationMapEntry {
            constant_id: i as u32,
            offset: (i * 4) as u32,
            size: 4,
        })
        .collect();
    let bytes = data.iter().flat_map(|v| v.to_ne_bytes()).collect();
    (bytes, entries)
}

impl Kernel {
    /// Baut den Kern `name` aus dem SPIR-V `spv` mit `local` Threads je Gruppe, fester Subgruppe `subgroup`
    /// (0 = Treiberwahl), Spezialisierungskonstanten `spec` (ab Nummer 1) und `push_size` Bytes Push-Konstanten.
    pub fn new(
        dev: &Arc<Dev>,
        name: &str,
        spv: &[u8],
        local: u32,
        subgroup: u32,
        spec: &[u32],
        push_size: u32,
    ) -> VkResult<Kernel> {
        let code = ash::util::read_spv(&mut std::io::Cursor::new(spv))
            .map_err(|e| VkError(format!("SPIR-V {name}: {e}")))?;
        if subgroup != 0
            && (!local.is_multiple_of(subgroup)
                || subgroup < dev.info.subgroup_min
                || subgroup > dev.info.subgroup_max)
        {
            return verr(format!(
                "{name}: Subgruppe {subgroup} passt nicht zu {local} Threads"
            ));
        }
        let d = &dev.device;
        // SAFETY: `code` ist ausgerichtetes SPIR-V (Woerter aus `read_spv`, Magie geprueft), die Struktur
        // zeigt nur auf `code`, das den Aufruf ueberlebt.
        let sm = unsafe {
            d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)?
        };
        let res = Self::build(dev, sm, local, subgroup, spec, push_size);
        // SAFETY: das Modul wird nur fuer die Pipeline-Erzeugung gebraucht, die abgeschlossen ist.
        unsafe { d.destroy_shader_module(sm, None) };
        let (pipeline, layout) = res.map_err(|e| VkError(format!("Pipeline {name}: {e}")))?;
        Ok(Kernel {
            raw: Arc::new(RawKernel {
                dev: dev.clone(),
                pipeline,
                layout,
            }),
            push_size,
            local,
            subgroup,
            name: name.into(),
        })
    }

    /// Layout + Compute-Pipeline aus dem Modul `sm`
    fn build(
        dev: &Arc<Dev>,
        sm: vk::ShaderModule,
        local: u32,
        subgroup: u32,
        spec: &[u32],
        push_size: u32,
    ) -> Result<(vk::Pipeline, vk::PipelineLayout), String> {
        let d = &dev.device;
        let (bytes, entries) = spec_data(local, spec);
        let si = vk::SpecializationInfo::default()
            .map_entries(&entries)
            .data(&bytes);
        let mut req = vk::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default()
            .required_subgroup_size(subgroup);
        let mut stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(sm)
            .name(c"main")
            .specialization_info(&si);
        if subgroup != 0 {
            stage = stage
                .push_next(&mut req)
                .flags(vk::PipelineShaderStageCreateFlags::REQUIRE_FULL_SUBGROUPS);
        }
        let pcr = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::COMPUTE,
            offset: 0,
            size: push_size,
        }];
        let lci = if push_size > 0 {
            vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&pcr)
        } else {
            vk::PipelineLayoutCreateInfo::default()
        };
        // SAFETY: die Struktur zeigt nur auf `pcr`, das den Aufruf ueberlebt.
        let layout =
            unsafe { d.create_pipeline_layout(&lci, None) }.map_err(|e| format!("{e:?}"))?;
        let ci = [vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(layout)];
        // SAFETY: alle Zeiger (Stufe, Spezialisierung, Subgruppen-Vorgabe, Name "main") zeigen auf lokale
        // Werte bzw. 'static-Daten, die den Aufruf ueberleben; Modul und Layout sind gueltig. Die verlangte
        // Subgruppe liegt im gemeldeten Bereich (in `new` geprueft).
        let res = unsafe { d.create_compute_pipelines(vk::PipelineCache::null(), &ci, None) };
        match res {
            Ok(p) => Ok((p[0], layout)),
            Err((_, e)) => {
                // SAFETY: das Layout gehoert keiner Pipeline und wird nicht mehr benutzt.
                unsafe { d.destroy_pipeline_layout(layout, None) };
                Err(format!("{e:?}"))
            }
        }
    }
}
