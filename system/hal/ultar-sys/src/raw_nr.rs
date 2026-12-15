//! The system call numbers of `raw.rs`, per architecture.

#[cfg(target_arch = "x86_64")]
mod arch {
    pub const CLOSE: usize = 3;
    pub const RT_SIGPROCMASK: usize = 14;
    pub const GETSOCKOPT: usize = 55;
    pub const FCNTL: usize = 72;
    pub const PRCTL: usize = 157;
    pub const UNSHARE: usize = 272;
    pub const SIGNALFD4: usize = 289;
    pub const IOCTL: usize = 16;
    pub const SYSLOG: usize = 103;
}

#[cfg(target_arch = "aarch64")]
mod arch {
    pub const FCNTL: usize = 25;
    pub const CLOSE: usize = 57;
    pub const SIGNALFD4: usize = 74;
    pub const RT_SIGPROCMASK: usize = 135;
    pub const UNSHARE: usize = 97;
    pub const PRCTL: usize = 167;
    pub const GETSOCKOPT: usize = 209;
    pub const IOCTL: usize = 29;
    pub const SYSLOG: usize = 116;
}

/// 32-bit ARM (EABI): Linux of the RK3128 TV box (docs/integration/tv-box-rk3128.md).
#[cfg(target_arch = "arm")]
mod arch {
    pub const CLOSE: usize = 6;
    pub const IOCTL: usize = 54;
    pub const FCNTL: usize = 55;
    pub const SYSLOG: usize = 103;
    pub const PRCTL: usize = 172;
    pub const RT_SIGPROCMASK: usize = 175;
    pub const GETSOCKOPT: usize = 295;
    pub const UNSHARE: usize = 337;
    pub const SIGNALFD4: usize = 355;
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64", target_arch = "arm")))]
compile_error!("ultar-sys supports x86_64, aarch64 and arm only");

pub use arch::*;
