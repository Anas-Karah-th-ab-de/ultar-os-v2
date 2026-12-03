//! Registers of the NPU 3720 (Meteor Lake / Arrow Lake): the buttress of that generation and the
//! IP block. Offsets and bit meanings as the Linux `ivpu` driver describes them
//! (`ivpu_hw_btrs_reg.h`, `ivpu_hw_ip_reg.h`).

use crate::hw::{genmask, Reg};

// --- buttress (BAR4) ---

/// Work point request: lowest and highest PLL ratio.
pub const WP_REQ_PAYLOAD0: Reg = Reg::b(0x08);
/// Lowest ratio.
pub const WP_MIN_RATIO: u32 = genmask(15, 0);
/// Highest ratio.
pub const WP_MAX_RATIO: u32 = genmask(31, 16);
/// Work point request: target ratio and energy/performance preference.
pub const WP_REQ_PAYLOAD1: Reg = Reg::b(0x0c);
/// Target ratio.
pub const WP_TARGET_RATIO: u32 = genmask(15, 0);
/// Energy/performance preference.
pub const WP_EPP: u32 = genmask(31, 16);
/// Work point request: configuration (tiles and PLL divider).
pub const WP_REQ_PAYLOAD2: Reg = Reg::b(0x10);
/// Configuration.
pub const WP_CONFIG: u32 = genmask(15, 0);
/// Work point request: command.
pub const WP_REQ_CMD: Reg = Reg::b(0x14);
/// Send the request; reads 0 again when the power unit took it.
pub const WP_REQ_CMD_SEND: u32 = 1 << 0;
/// The PLL ratio in use.
pub const CURRENT_PLL: Reg = Reg::b(0x1c);
/// Ratio.
pub const CURRENT_PLL_RATIO: u32 = genmask(15, 0);
/// Frequency fuse: lowest and nominal ratio.
pub const FMIN_FUSE: Reg = Reg::b(0x24);
/// Lowest ratio.
pub const FMIN_FUSE_MIN_RATIO: u32 = genmask(7, 0);
/// Nominal ("PN") ratio.
pub const FMIN_FUSE_PN_RATIO: u32 = genmask(15, 8);
/// Frequency fuse: highest ratio.
pub const FMAX_FUSE: Reg = Reg::b(0x28);
/// Highest ratio.
pub const FMAX_FUSE_MAX_RATIO: u32 = genmask(7, 0);
/// Tile fuse.
pub const TILE_FUSE: Reg = Reg::b(0x2c);
/// PLL status.
pub const PLL_STATUS: Reg = Reg::b(0x40);
/// The PLL is locked.
pub const PLL_STATUS_LOCK: u32 = 1 << 1;
/// NPU status.
pub const VPU_STATUS: Reg = Reg::b(0x44);
/// Powered and clocked.
pub const VPU_STATUS_READY: u32 = 1 << 0;
/// Nothing running.
pub const VPU_STATUS_IDLE: u32 = 1 << 1;
/// Reset of the IP.
pub const VPU_IP_RESET: Reg = Reg::b(0x50);
/// Start the reset; reads 0 again when it is done.
pub const VPU_IP_RESET_TRIGGER: u32 = 1 << 0;
/// Low-power state D0i3.
pub const VPU_D0I3_CONTROL: Reg = Reg::b(0x60);
/// A change of the state is in progress.
pub const VPU_D0I3_INPROGRESS: u32 = 1 << 0;
/// In (or asked into) D0i3.
pub const VPU_D0I3_I3: u32 = 1 << 2;

// --- IP block (BAR0) ---

/// Host subsystem clocks: set.
pub const HOST_SS_CPR_CLK_SET: Reg = Reg::ip(0x84);
/// Host subsystem resets: set (take out of reset).
pub const HOST_SS_CPR_RST_SET: Reg = Reg::ip(0x94);
/// Host subsystem resets: clear (put into reset).
pub const HOST_SS_CPR_RST_CLR: Reg = Reg::ip(0x98);
/// Always-on part; reads 0 once the IP block answers.
pub const CPR_AON: u32 = 1 << 0;
/// Top interconnect.
pub const CPR_TOP_NOC: u32 = 1 << 1;
/// Display/inference subsystem master.
pub const CPR_DSS_MAS: u32 = 1 << 10;
/// Processor subsystem master.
pub const CPR_MSS_MAS: u32 = 1 << 11;
/// Hardware version.
pub const HOST_SS_HW_VERSION: Reg = Reg::ip(0x108);
/// SoC revision.
pub const HW_VERSION_SOC_REVISION: u32 = genmask(7, 0);
/// SoC number.
pub const HW_VERSION_SOC_NUMBER: u32 = genmask(15, 8);
/// NPU generation.
pub const HW_VERSION_VPU_GENERATION: u32 = genmask(23, 16);
/// Host interconnect: request to leave the quiescent state.
pub const HOST_SS_NOC_QREQN: Reg = Reg::ip(0x154);
/// Host interconnect: accepted.
pub const HOST_SS_NOC_QACCEPTN: Reg = Reg::ip(0x158);
/// Host interconnect: denied.
pub const HOST_SS_NOC_QDENY: Reg = Reg::ip(0x15c);
/// The SoC MMIO port of the host interconnect.
pub const NOC_TOP_SOCMMIO: u32 = 1 << 0;
/// Top interconnect: request.
pub const TOP_NOC_QREQN: Reg = Reg::ip(0x160);
/// Top interconnect: accepted.
pub const TOP_NOC_QACCEPTN: Reg = Reg::ip(0x164);
/// Top interconnect: denied.
pub const TOP_NOC_QDENY: Reg = Reg::ip(0x168);
/// Processor control port.
pub const TOP_NOC_CPU_CTRL: u32 = 1 << 0;
/// Host interface L2 cache port.
pub const TOP_NOC_HOSTIF_L2CACHE: u32 = 1 << 1;
/// Power island isolation.
pub const AON_PWR_ISO_EN0: Reg = Reg::ip(0x3_0020);
/// Power island enable.
pub const AON_PWR_ISLAND_EN0: Reg = Reg::ip(0x3_0024);
/// Power island trickle (pre-charge) enable.
pub const AON_PWR_ISLAND_TRICKLE_EN0: Reg = Reg::ip(0x3_0028);
/// Power island status.
pub const AON_PWR_ISLAND_STATUS0: Reg = Reg::ip(0x3_002c);
/// The island of the NPU's processor.
pub const PWR_MSS_CPU: u32 = 1 << 3;
/// Idle generator.
pub const AON_VPU_IDLE_GEN: Reg = Reg::ip(0x3_0200);
/// Idle generator on.
pub const VPU_IDLE_GEN_EN: u32 = 1 << 0;
/// Marks the inference subsystem active.
pub const AON_DPU_ACTIVE: Reg = Reg::ip(0x3_0204);
/// Active.
pub const DPU_ACTIVE: u32 = 1 << 0;

// --- buttress (BAR4), read for the boot parameters ---

/// Where the power unit's telemetry window lies (passed on to the firmware).
pub const TELEMETRY_OFFSET: Reg = Reg::b(0x80);
/// Size of the telemetry window.
pub const TELEMETRY_SIZE: Reg = Reg::b(0x84);
/// Telemetry switched on.
pub const TELEMETRY_ENABLE: Reg = Reg::b(0x88);

// --- IP block (BAR0): host interface of the NPU's MMU, processor start, IPC, doorbells ---

/// Overrides of the MMU's page table walker (snooping).
pub const TCU_PTW_OVERRIDES: Reg = Reg::ip(0x36_0000);
/// Override the no-snoop attribute.
pub const PTW_NOSNOOP_OVERRIDE_EN: u32 = 1 << 3;
/// Writes of the walker do not snoop.
pub const PTW_AW_NOSNOOP: u32 = 1 << 4;
/// Reads of the walker do not snoop.
pub const PTW_AR_NOSNOOP: u32 = 1 << 5;
/// Which translation units pass a substream id (context) to the MMU.
pub const TBU_MMUSSIDV: Reg = Reg::ip(0x36_0004);
/// Units 0 and 2, reads and writes (the processor and the DMA engines).
pub const TBU_SSID_VALID: u32 = 0b11_0011;
/// Reset and run vector of the NPU's processor.
pub const LEON_RT_VEC: Reg = Reg::ip(0x0601_0040);
/// Leave reset and run.
pub const RT_VEC_RSTRUN0: u32 = 1 << 0;
/// Resume pulse.
pub const RT_VEC_RESUME0: u32 = 1 << 1;
/// Reset vector (cleared: start at the loading address).
pub const RT_VEC_RSTVEC: u32 = genmask(31, 4);
/// Where the processor starts (entry point >> 9) and "done".
pub const LOADING_ADDRESS_LO: Reg = Reg::ip(0x4_1040);
/// The address is written.
pub const LOADING_DONE: u32 = 1 << 0;
/// Buttress: interrupt status (frequency change, ATS error, UFI error).
pub const BTRS_INTERRUPT_STAT: Reg = Reg::b(0x04);
/// Buttress: mask of the buttress' own interrupt sources (1: masked).
pub const BTRS_LOCAL_INT_MASK: Reg = Reg::b(0x30);
/// Buttress: mask of the device's interrupt as a whole (bit 0 set: masked).
pub const BTRS_GLOBAL_INT_MASK: Reg = Reg::b(0x34);
/// Firewall interrupt enable of the host subsystem.
pub const FW_SOC_IRQ_EN: Reg = Reg::ip(0x170);
/// Interrupt status (64 bit: two registers).
pub const ICB_STATUS_0: Reg = Reg::ip(0x1_0210);
/// Second half of the interrupt status.
pub const ICB_STATUS_1: Reg = Reg::ip(0x1_0214);
/// Interrupt clear.
pub const ICB_CLEAR_0: Reg = Reg::ip(0x1_0220);
/// Interrupt clear, second half.
pub const ICB_CLEAR_1: Reg = Reg::ip(0x1_0224);
/// Interrupt enable (64 bit).
pub const ICB_ENABLE_0: Reg = Reg::ip(0x1_0240);
/// Host IPC FIFO has entries.
pub const ICB_HOST_IPC_FIFO: u32 = 1 << 4;
/// MMU interrupt lines 0..2.
pub const ICB_MMU_IRQS: u32 = 0b111 << 5;
/// Host side of the IPC FIFO: next address (reading pops it).
pub const HOST_IPC_FIFO_ATM: Reg = Reg::ip(0x2_00f4);
/// Host side of the IPC FIFO: fill level.
pub const HOST_IPC_FIFO_STAT: Reg = Reg::ip(0x2_00fc);
/// Number of entries.
pub const IPC_FIFO_FILL_LEVEL: u32 = genmask(23, 16);
/// The NPU's side of the IPC FIFO: the driver writes a message address here.
pub const CPU_IPC_FIFO: Reg = Reg::ip(0x0602_00f0);
/// Watchdog of the NPU's processor: value.
pub const TIM_WATCHDOG: Reg = Reg::ip(0x0602_009c);
/// Watchdog enable.
pub const TIM_WDOG_EN: Reg = Reg::ip(0x0602_00a4);
/// Write unlock for the timer block.
pub const TIM_SAFE: Reg = Reg::ip(0x0602_00a8);
/// The unlock value.
pub const TIM_SAFE_ENABLE: u32 = 0xf1d0_dead;
/// Free running counter of the NPU (low half; for logs).
pub const TIM_PERF_FREE_CNT: Reg = Reg::ip(0x0602_9000);
/// Doorbell 0; doorbell `n` is `n * DOORBELL_STRIDE` further.
pub const DOORBELL_0: Reg = Reg::ip(0x0630_0000);
/// Distance between doorbells.
pub const DOORBELL_STRIDE: u32 = 0x1000;
/// Ring.
pub const DOORBELL_SET: u32 = 1 << 0;

// --- the NPU's MMU (an SMMUv3 inside the IP block) ---

/// Identification 0.
pub const MMU_IDR0: Reg = Reg::ip(0x20_0000);
/// Identification 1, 3 and 5 (queue sizes, features, address sizes and granules).
pub const MMU_IDR1: Reg = Reg::ip(0x20_0004);
/// Identification 3.
pub const MMU_IDR3: Reg = Reg::ip(0x20_000c);
/// Identification 5.
pub const MMU_IDR5: Reg = Reg::ip(0x20_0014);
/// Control 0 (enables).
pub const MMU_CR0: Reg = Reg::ip(0x20_0020);
/// Control 0 as taken over.
pub const MMU_CR0ACK: Reg = Reg::ip(0x20_0024);
/// Control 1 (cacheability of tables and queues).
pub const MMU_CR1: Reg = Reg::ip(0x20_0028);
/// Interrupt control.
pub const MMU_IRQ_CTRL: Reg = Reg::ip(0x20_0050);
/// Interrupt control as taken over.
pub const MMU_IRQ_CTRLACK: Reg = Reg::ip(0x20_0054);
/// Global errors.
pub const MMU_GERROR: Reg = Reg::ip(0x20_0060);
/// Stream table base (64 bit).
pub const MMU_STRTAB_BASE: Reg = Reg::ip(0x20_0080);
/// Stream table configuration.
pub const MMU_STRTAB_BASE_CFG: Reg = Reg::ip(0x20_0088);
/// Command queue base (64 bit).
pub const MMU_CMDQ_BASE: Reg = Reg::ip(0x20_0090);
/// Command queue producer.
pub const MMU_CMDQ_PROD: Reg = Reg::ip(0x20_0098);
/// Command queue consumer.
pub const MMU_CMDQ_CONS: Reg = Reg::ip(0x20_009c);
/// Consumer index with wrap bit.
pub const MMU_CMDQ_CONS_VAL: u32 = genmask(23, 0);
/// Command error.
pub const MMU_CMDQ_CONS_ERR: u32 = genmask(30, 24);
/// Event queue base (64 bit).
pub const MMU_EVTQ_BASE: Reg = Reg::ip(0x20_00a0);
/// Event queue producer (secure page).
pub const MMU_EVTQ_PROD_SEC: Reg = Reg::ip(0x21_00a8);
/// Event queue consumer (secure page).
pub const MMU_EVTQ_CONS_SEC: Reg = Reg::ip(0x21_00ac);
