//! Rechenkerne (Compute-Pipelines) aus eingebettetem SPIR-V.
//!
//! Spezialisierungskonstante 0 ist immer die Arbeitsgruppengroesse (`local_size_x_id = 0`),
//! weitere Konstanten 1.. kommen aus `spec`. Die Subgruppengroesse wird fest verlangt
//! (`requiredSubgroupSize`, volle Subgruppen).

use std::sync::Arc;

use ash::vk;

use super::ctx::{verr, Dev, VkError, VkResult};

pub struct Kernel {
    dev: Arc<Dev>,
    pub pipeline: vk::Pipeline,
    pub layout: vk::PipelineLayout,
    pub push_size: u32,
    /// Threads je Arbeitsgruppe
    pub local: u32,
    /// Feste Subgruppengroesse (0 = Treiberwahl)
    pub subgroup: u32,
    pub name: String,
}

impl Kernel {
    pub fn new(
        dev: &Arc<Dev>,
        name: &str,
        local: u32,
        subgroup: u32,
        spec: &[u32],
        push_size: u32,
    ) -> VkResult<Kernel> {
        let spv = super::spv::spirv(name)
            .ok_or_else(|| VkError(format!("Kern {name} nicht eingebettet")))?;
        let code = ash::util::read_spv(&mut std::io::Cursor::new(spv))
            .map_err(|e| VkError(format!("SPIR-V {name}: {e}")))?;
        if subgroup != 0
            && (local % subgroup != 0
                || subgroup < dev.info.subgroup_min
                || subgroup > dev.info.subgroup_max)
        {
            return verr(format!(
                "{name}: Subgruppe {subgroup} passt nicht zu {local} Threads"
            ));
        }
        let d = &dev.device;
        let sm = unsafe {
            d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)?
        };
        let mut data: Vec<u32> = vec![local];
        data.extend_from_slice(spec);
        let entries: Vec<vk::SpecializationMapEntry> = (0..data.len())
            .map(|i| vk::SpecializationMapEntry {
                constant_id: i as u32,
                offset: (i * 4) as u32,
                size: 4,
            })
            .collect();
        let bytes: &[u8] =
            unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 4) };
        let si = vk::SpecializationInfo::default()
            .map_entries(&entries)
            .data(bytes);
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
        let layout = unsafe { d.create_pipeline_layout(&lci, None)? };
        let ci = [vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(layout)];
        let res = unsafe { d.create_compute_pipelines(vk::PipelineCache::null(), &ci, None) };
        unsafe { d.destroy_shader_module(sm, None) };
        let pipeline = match res {
            Ok(p) => p[0],
            Err((_, e)) => {
                unsafe { d.destroy_pipeline_layout(layout, None) };
                return verr(format!("Pipeline {name}: {e:?}"));
            }
        };
        Ok(Kernel {
            dev: dev.clone(),
            pipeline,
            layout,
            push_size,
            local,
            subgroup,
            name: name.into(),
        })
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        unsafe {
            self.dev.device.destroy_pipeline(self.pipeline, None);
            self.dev.device.destroy_pipeline_layout(self.layout, None);
        }
    }
}
