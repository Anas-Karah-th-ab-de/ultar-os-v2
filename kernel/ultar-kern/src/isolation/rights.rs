//! Per-process rights: a bit set that is inherited and can only shrink.
//!
//! Programs started by the kernel hold every right (the behaviour before rights existed), except
//! `ultar-init`: it starts with [`Rights::INIT`], the rights its services keep and its own, and the
//! developer access `ultar-sshd` with [`Rights::DEVELOPER`]. A right is
//! checked at the system call it guards; there is no operation that adds a right.

/// Set of rights of one thread group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rights(u64);

impl Rights {
    /// Change the file tree view: mount, umount, pivot_root, chroot, new namespaces, setns.
    pub const MOUNT: Rights = Rights(1 << 0);
    /// Administer the network: firewall and mesh configuration.
    pub const NET_ADMIN: Rights = Rights(1 << 1);
    /// Load or unload kernel drivers.
    pub const LOAD_DRIVER: Rights = Rights(1 << 2);
    /// Signal processes other than the own group and its descendants.
    pub const KILL_ANY: Rights = Rights(1 << 3);
    /// Set the system clock.
    pub const SET_TIME: Rights = Rights(1 << 4);
    /// Open raw devices (frame buffer, input devices).
    pub const RAW_DEVICE: Rights = Rights(1 << 5);
    /// Restart or power off the machine.
    pub const REBOOT: Rights = Rights(1 << 6);
    /// Manage resource groups: create and remove groups, set or raise limits, move processes
    /// between groups (the group tree under `/sys/fs/cgroup`), raise the largest pipe size.
    pub const MANAGE_GROUPS: Rights = Rights(1 << 7);
    /// Change user and group ids freely (`setuid`, `setgid`, `setgroups` …); without it a process
    /// can only move between the ids it already has.
    pub const SET_ID: Rights = Rights(1 << 8);
    /// Act on files regardless of their owner and mode: read, write, search and remove anything,
    /// `chown`, `chmod` of files of others. (What "being root" means for files on Linux.)
    pub const FILE_ADMIN: Rights = Rights(1 << 9);
    /// Talk to a Bluetooth controller through its raw HCI node `/dev/ultar/hciN` (the Bluetooth
    /// service). Neither `RAW_DEVICE` nor `FILE_ADMIN` opens that node: only this right does.
    pub const BLUETOOTH: Rights = Rights(1 << 10);
    /// Create virtual input devices through `/dev/ultar/uinput` (the Bluetooth service for its
    /// keyboards and mice, remote control). Neither `RAW_DEVICE` nor `FILE_ADMIN` opens that node.
    pub const INPUT_INJECT: Rights = Rights(1 << 11);
    /// Play and record sound through the running streams `/dev/ultar/pcm` (the call service).
    /// Neither `RAW_DEVICE` nor `FILE_ADMIN` opens that node: only this right does.
    pub const SOUND: Rights = Rights(1 << 12);
    /// Take pictures from a camera through `/dev/ultar/kamera` (the call service). Neither
    /// `RAW_DEVICE` nor `FILE_ADMIN` opens that node: only this right does.
    pub const CAMERA: Rights = Rights(1 << 13);
    /// Change owner and group of entries inside the own cell – far narrower than `FILE_ADMIN`
    /// (`docs/archiv/integration/zell-chown.md`): only for a confined view, only on an entry that lies on
    /// one of the view's writable mounts whose source is not the whole host tree, never in the
    /// kernel's trees, and the set-id bits are always cleared. The install cell of foreign packages
    /// needs it (`dpkg`/`apt` hand files to `_apt` and other system users).
    pub const CELL_CHOWN: Rights = Rights(1 << 14);
    /// Compute on the graphics unit through `/dev/dri/renderD128` (the model service). It opens that
    /// node and nothing else: no frame buffer, no input device, none of the other raw devices.
    pub const COMPUTE: Rights = Rights(1 << 15);
    /// Set group and mode of device nodes below `/dev` and announce an input node again – far
    /// narrower than `FILE_ADMIN` (`perm/dev.rs`): only outside a cell, only device nodes, never an
    /// ordinary file or another tree; never a node the kernel gates itself (`/dev/ultar/…`: service nodes, raw
    /// partitions) or a terminal; the owner stays root, the group is never one of the holder's own
    /// and the bits for everybody never grow – so nothing the holder sets opens a device to itself.
    /// The seat service needs it (`ultar-devd-seat`: input and display nodes for the group `seat`).
    pub const DEVICE_NODES: Rights = Rights(1 << 16);
    /// Drive one PCI device from a process (`/dev/ultar/pci`, `svcdev/pci.rs`; ADR
    /// `adr-treiber-benutzermodus`): its register pages, DMA buffers in its own IOMMU domain and its
    /// message interrupts – only devices the kernel leaves to user mode and only those in the
    /// process's device window (`prctl(PR_ULTAR_DEVICE_WINDOW)`); without a window it opens nothing.
    /// Far narrower than `LOAD_DRIVER` (no kernel code, no other device, no memory outside the domain).
    pub const DEVICE_HANDLE: Rights = Rights(1 << 17);
    /// Say which devices plugged into a USB4 port may have PCIe (`/sys/kernel/ultar/usb4`, `drivers/usb4_consent.rs`): the
    /// device service, which asks the person and remembers the answer. It names devices that are allowed or not any
    /// more; it opens no device, and what an allowed one reaches stays its own IOMMU domain.
    pub const DEVICE_CONSENT: Rights = Rights(1 << 18);
    /// `close` need not wait for the medium for a file made new in a folder that is not finished (`*.new`,
    /// `ofile/late.rs`): the service that unpacks Linux areas, which brings all of it to the medium before the folder
    /// gets its name. It opens nothing and reaches no file of anybody else.
    pub const LATE_FILES: Rights = Rights(1 << 19);
    /// No right at all.
    pub const NONE: Rights = Rights(0);
    /// Every right: the set of programs started by the kernel.
    pub const ALL: Rights = Rights(0xfffff);
    /// The set `ultar-init` starts with as PID 1 (SECURITY-AUDIT K-11): what the shipped service files keep
    /// and what it needs itself (mount, set_id, file_admin, manage_groups for the start of a service,
    /// reboot for power off and restart) - every right but `LOAD_DRIVER`, which no service keeps. A
    /// service never holds more than this; the list is fixed in `system/core/ultar-init/tests/init_rights.rs`.
    pub const INIT: Rights = Rights(Rights::ALL.0 & !Rights::LOAD_DRIVER.0);
    /// The set the developer access `ultar-sshd` starts with (SECURITY-AUDIT S-03, plan 5.1): read its
    /// folder of user 850 and run the remote-control commands (`file_admin`), start every session as
    /// its own user 851 (`set_id`; the session keeps no right at all) and signal the surface and
    /// leftover sessions (`kill_any`). Not the firewall, raw partitions, drivers, mounts or a restart.
    /// The list with its reasons: `system/core/ultar-init/tests/kernel_started.rs`.
    pub const DEVELOPER: Rights = Rights(Rights::KILL_ANY.0 | Rights::SET_ID.0 | Rights::FILE_ADMIN.0);
    /// What the driver process of an input bus holds (ultar-usbtreiber): its controller through the
    /// device handle, its keyboards and mice as virtual input devices.
    pub const INPUT_DRIVER: Rights = Rights(Rights::DEVICE_HANDLE.0 | Rights::INPUT_INJECT.0);

    /// Raw bit mask (for `prctl`).
    pub fn bits(self) -> u64 {
        self.0
    }

    /// Whether every right in `other` is held.
    pub fn has(self, other: Rights) -> bool {
        self.0 & other.0 == other.0
    }

    /// Remove the rights named by the raw mask `mask`; unknown bits are ignored.
    pub fn drop_mask(&mut self, mask: u64) {
        self.0 &= !mask;
    }

    /// Right that answers to a Linux capability number, if this kernel models it.
    pub fn from_linux_cap(cap: u64) -> Option<Rights> {
        match cap {
            // CAP_CHOWN, CAP_DAC_OVERRIDE, CAP_DAC_READ_SEARCH, CAP_FOWNER
            0..=3 => Some(Rights::FILE_ADMIN),
            // CAP_SETGID, CAP_SETUID
            6 | 7 => Some(Rights::SET_ID),
            5 => Some(Rights::KILL_ANY),
            12 => Some(Rights::NET_ADMIN),
            16 => Some(Rights::LOAD_DRIVER),
            17 => Some(Rights::RAW_DEVICE),
            21 => Some(Rights::MOUNT),
            22 => Some(Rights::REBOOT),
            24 => Some(Rights::MANAGE_GROUPS),
            25 => Some(Rights::SET_TIME),
            _ => None,
        }
    }
}
