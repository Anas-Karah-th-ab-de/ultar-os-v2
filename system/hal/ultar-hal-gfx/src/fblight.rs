//! The brightness of the monitor behind a frame buffer of the Ultar kernel (DDC/CI over the wires
//! its identification data came from, `kernel/ultar-kern/src/drivers/intel_display/helligkeit.rs`).
//! A monitor without such a control, another driver, Linux: [`HalError::NotSupported`].

use std::fs::File;
use ultar_hal::{HalError, HalResult, Level};

/// Asks: two words, the value now and the largest one.
const BRIGHTNESS: rustix::ioctl::Opcode = 0x5546_4201;
/// Sets it; the argument is the value itself.
const BRIGHTNESS_SET: rustix::ioctl::Opcode = 0x5546_4202;

fn refused(errno: rustix::io::Errno) -> HalError {
    match errno {
        rustix::io::Errno::NOTTY | rustix::io::Errno::INVAL => HalError::NotSupported,
        other => HalError::Io(other.raw_os_error()),
    }
}

/// `(now, most)` as the monitor counts.
fn ask(file: &File) -> HalResult<(u32, u32)> {
    // SAFETY: the kernel writes exactly two `u32` for this request; the output is that array.
    let [now, most] =
        unsafe { rustix::ioctl::ioctl(file, rustix::ioctl::Getter::<BRIGHTNESS, [u32; 2]>::new()) }
            .map_err(refused)?;
    if most == 0 {
        return Err(HalError::NotSupported);
    }
    Ok((now.min(most), most))
}

/// The brightness as a level of what the monitor can.
pub fn get(file: &File) -> HalResult<Level> {
    let (now, most) = ask(file)?;
    Ok(level(now, most))
}

fn level(now: u32, most: u32) -> Level {
    let permille = (u64::from(now) * 1000 + u64::from(most) / 2) / u64::from(most.max(1));
    Level::from_permille(permille.min(1000) as u16).unwrap_or(Level::MAX)
}

/// Sets it.
pub fn set(file: &File, to: Level) -> HalResult<()> {
    let (_, most) = ask(file)?;
    // SAFETY: the request takes the value as an integer argument, no memory.
    unsafe {
        rustix::ioctl::ioctl(
            file,
            rustix::ioctl::IntegerSetter::<BRIGHTNESS_SET>::new_usize(to.scale_to(most) as usize),
        )
    }
    .map_err(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monitors_steps_become_a_level_and_come_back() {
        assert_eq!(level(30, 100).permille(), 300);
        assert_eq!(level(255, 255), Level::MAX);
        for most in [1, 3, 100, 255, 500] {
            for now in 0..=most {
                assert_eq!(level(now, most).scale_to(most), now, "{now} of {most}");
            }
        }
        // more steps than a level has: at most the next one
        for now in 0..=1023 {
            assert!(level(now, 1023).scale_to(1023).abs_diff(now) <= 1, "{now}");
        }
    }

    #[test]
    fn a_file_that_is_no_frame_buffer_has_no_brightness() {
        let file = File::open("/dev/null").unwrap();
        assert_eq!(get(&file), Err(HalError::NotSupported));
        assert_eq!(set(&file, Level::MAX), Err(HalError::NotSupported));
    }
}
