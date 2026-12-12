//! Lima job frames into the vendor driver's job structures. Both describe the same hardware
//! registers; they differ in how the per-core addresses of a multi-core fragment job travel.

use crate::{lima, uk};

/// GP (vertex) job: the six frame registers are the same in both interfaces.
pub fn gp_job(frame: &lima::GpFrame, user_job: u64, fence: uk::Fence) -> uk::GpStartJob {
    uk::GpStartJob {
        user_job_ptr: user_job,
        frame_registers: frame.frame,
        frame_builder_id: 1,
        flush_id: user_job as u32,
        fence,
        ..Default::default()
    }
}

/// Register indices inside the PP frame (`MALI200_REG_ADDR_FRAME` 0x00, `..._STACK` 0x30; word 3
/// holds the flags – Mesa's `PP Frame` layout in `genxml/common.xml`).
const PP_REG_FRAME: usize = 0;
const PP_REG_STACK: usize = 12;

/// PP (fragment) job on a Mali-400. Lima hands the polygon-list and stack addresses of every
/// core in arrays and lets the kernel patch them into each core's copy of the frame; the vendor
/// driver takes core 0's in the frame itself and those of cores 1..n in
/// `frame_registers_addr_frame/_stack`.
pub fn pp_job(
    frame: &lima::M400PpFrame,
    cores: u32,
    user_job: u64,
    fence: uk::Fence,
) -> Result<uk::PpStartJob, i32> {
    let n = frame.num_pp;
    if n == 0 || n > 4 || n > cores {
        return Err(libc::EINVAL);
    }
    let mut job = uk::PpStartJob {
        user_job_ptr: user_job,
        frame_registers: frame.frame,
        num_cores: n,
        frame_builder_id: 1,
        flush_id: user_job as u32,
        fence,
        ..Default::default()
    };
    job.frame_registers[PP_REG_FRAME] = frame.plbu_array_address[0];
    job.frame_registers[PP_REG_STACK] = frame.fragment_stack_address[0];
    for i in 1..n as usize {
        job.frame_registers_addr_frame[i - 1] = frame.plbu_array_address[i];
        job.frame_registers_addr_stack[i - 1] = frame.fragment_stack_address[i];
    }
    let w = lima::PP_WB_REGS;
    job.wb0_registers.copy_from_slice(&frame.wb[..w]);
    job.wb1_registers.copy_from_slice(&frame.wb[w..2 * w]);
    job.wb2_registers.copy_from_slice(&frame.wb[2 * w..]);
    Ok(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gp_frames_pass_through() {
        let f = lima::GpFrame {
            frame: [1, 2, 3, 4, 5, 6],
        };
        let j = gp_job(&f, 7, uk::Fence::NONE);
        assert_eq!(j.frame_registers, [1, 2, 3, 4, 5, 6]);
        assert_eq!(j.user_job_ptr, 7);
        assert_eq!(j.fence.sync_fd, -1);
    }

    #[test]
    fn per_core_addresses_move_into_the_vendor_slots() {
        let mut f = lima::M400PpFrame::default();
        for (i, r) in f.frame.iter_mut().enumerate() {
            *r = 100 + i as u32;
        }
        for (i, r) in f.wb.iter_mut().enumerate() {
            *r = 1000 + i as u32;
        }
        f.num_pp = 2;
        f.plbu_array_address = [0xa0, 0xa1, 0, 0];
        f.fragment_stack_address = [0xb0, 0xb1, 0, 0];
        let j = pp_job(&f, 2, 9, uk::Fence::NONE).unwrap();
        assert_eq!(j.frame_registers[0], 0xa0);
        assert_eq!(j.frame_registers[12], 0xb0);
        assert_eq!(j.frame_registers[3], 103, "the flags stay");
        assert_eq!(j.frame_registers[1], 101);
        assert_eq!(j.frame_registers[22], 122);
        assert_eq!(j.frame_registers_addr_frame[0], 0xa1);
        assert_eq!(j.frame_registers_addr_stack[0], 0xb1);
        assert_eq!(j.frame_registers_addr_frame[1], 0);
        assert_eq!(j.num_cores, 2);
        assert_eq!(j.wb0_registers[0], 1000);
        assert_eq!(j.wb1_registers[0], 1012);
        assert_eq!(j.wb2_registers[11], 1035);
    }

    #[test]
    fn more_cores_than_the_chip_has_are_refused() {
        let f = lima::M400PpFrame {
            num_pp: 3,
            ..Default::default()
        };
        assert_eq!(pp_job(&f, 2, 1, uk::Fence::NONE).unwrap_err(), libc::EINVAL);
        let f = lima::M400PpFrame {
            num_pp: 0,
            ..Default::default()
        };
        assert!(pp_job(&f, 2, 1, uk::Fence::NONE).is_err());
    }
}
