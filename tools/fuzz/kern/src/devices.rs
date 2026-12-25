//! Kernel modules about devices whose own `#[test]` need no machine, unchanged. The kernel itself
//! has no host tests: a test there runs only when its file is taken in here (`tools/ci/testdeckung.py`
//! says which are not). What they take from the rest of the kernel is stood in for in [`pci`],
//! [`iommu`] and lib.rs.

/// The texts of `/proc/ultar/ident`.
#[path = "../../../../kernel/ultar-kern/src/ident/text.rs"]
#[rustfmt::skip]
mod ident_text;

/// The contracts of the NVIDIA driver.
#[path = "../../../../kernel/ultar-kern/src/drivers/nvidia/mod.rs"]
#[rustfmt::skip]
mod nvidia;

/// What the kernel says about an NVIDIA card before it has a driver.
#[path = "../../../../kernel/ultar-kern/src/drivers/nvidia_display.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
mod nvidia_display;

/// The line interrupts of a device handle: one report per wait.
#[path = "."]
#[allow(dead_code)]
#[rustfmt::skip]
mod handles {
    const SLOTS: usize = 16;
    fn report(_slot: usize, _entry: u16) {}

    #[path = "../../../../kernel/ultar-kern/src/svcdev/pci/leitung.rs"]
    mod leitung;
}

/// PCI devices whose registers read as zero and forget what is written.
#[allow(dead_code)]
pub mod pci {
    /// A base address register.
    #[derive(Clone, Copy)]
    pub struct Bar {
        pub addr: u64,
        pub size: u64,
        pub io: bool,
    }

    /// The kernel's `pci::PciDev`, the part these modules use.
    pub struct PciDev {
        pub bus: u8,
        pub dev: u8,
        pub func: u8,
        pub vendor: u16,
        pub device: u16,
        pub class: u8,
        pub subclass: u8,
        pub prog_if: u8,
        pub rev: u8,
        pub subsys_vendor: u16,
        pub subsys: u16,
        pub bars: [Option<Bar>; 6],
        pub driver: Option<&'static str>,
    }

    impl PciDev {
        pub fn r8(&self, _off: u8) -> u8 {
            0
        }
        pub fn r16(&self, _off: u8) -> u16 {
            0
        }
        pub fn r32(&self, _off: u8) -> u32 {
            0
        }
        pub fn w32(&self, _off: u8, _v: u32) {}
        pub fn caps(&self) -> alloc::vec::Vec<(u8, u8)> {
            alloc::vec::Vec::new()
        }
    }

    pub fn read32(_b: u8, _d: u8, _f: u8, _off: u8) -> u32 {
        0
    }
    pub fn read32x(_b: u8, _d: u8, _f: u8, _off: u16) -> Option<u32> {
        None
    }
}

/// Memory for a card: none here, so nothing pretends to be a transfer.
pub mod iommu {
    #[derive(Clone, Copy)]
    pub struct DmaDev;

    pub fn dma_alloc(_dev: DmaDev, _pages: usize) -> Option<u64> {
        None
    }
    pub fn dma_free(_addr: u64, _pages: usize) {}
}
