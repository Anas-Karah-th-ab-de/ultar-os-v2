//! What the cores prefer, speed or saving (`/sys/kernel/ultar/energy`). With Intel HWP a core chooses its own
//! speed between its lowest and its highest and weighs both with a number (IA32_HWP_REQUEST bits 24–31,
//! 0 = speed, 255 = saving). The energy mode of the settings comes here through the power service and init, who
//! alone holds the right [`REBOOT`](crate::isolation::rights::Rights::REBOOT) for the machine's power. A processor
//! without HWP or without that field (a virtual machine) has no choice: the file says `none`, a write is refused.
//!
//! The request is one of each core, so every core asks anew at its next tick after a write.

use crate::{paging, percpu};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const IA32_HWP_REQUEST: u32 = 0x774;
const ENODEV: i64 = 19;
const EINVAL: i64 = 22;
/// The words of the file and their number; the kernel starts with the first.
const WORDS: [(&str, u8); 3] = [("performance", 0x00), ("balanced", 0x40), ("saver", 0xff)];
/// Cores that follow (a core beyond them keeps the first word).
const CORES: usize = 256;

/// The cores' request has the field.
static CHOICE: AtomicBool = AtomicBool::new(false);
/// The number wanted …
static WANTED: AtomicU8 = AtomicU8::new(WORDS[0].1);
/// … and the one each core asked for last.
static ASKED: [AtomicU8; CORES] = [const { AtomicU8::new(WORDS[0].1) }; CORES];

/// A core switched HWP on with the preference 0; `eax` is its CPUID.06H:EAX (bit 10: the field is there).
pub fn begins(eax: u32) {
    if eax & (1 << 10) != 0 {
        CHOICE.store(true, Ordering::Relaxed);
    }
}

/// The word in effect, `none` without a choice.
pub fn text() -> &'static str {
    let wanted = WANTED.load(Ordering::Relaxed);
    let word = WORDS.iter().find(|(_, number)| *number == wanted).map(|(word, _)| *word);
    word.filter(|_| CHOICE.load(Ordering::Relaxed)).unwrap_or("none")
}

/// Takes one of the words.
pub fn control(text: &str) -> Result<(), i64> {
    let (_, number) = WORDS.iter().find(|(word, _)| *word == text).ok_or(-EINVAL)?;
    if !CHOICE.load(Ordering::Relaxed) {
        return Err(-ENODEV);
    }
    WANTED.store(*number, Ordering::Relaxed);
    Ok(())
}

/// On every core's tick: asks the processor anew when another word is in effect.
pub fn tick() {
    let wanted = WANTED.load(Ordering::Relaxed);
    let Some(asked) = ASKED.get(percpu::id()) else { return };
    if asked.load(Ordering::Relaxed) == wanted || !CHOICE.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: ring 0 in the timer interrupt of this core; HWP is on (`begins`), so the MSR exists
    unsafe {
        let request = paging::rdmsr(IA32_HWP_REQUEST) & !(0xff << 24);
        paging::wrmsr(IA32_HWP_REQUEST, request | (u64::from(wanted) << 24));
    }
    asked.store(wanted, Ordering::Relaxed);
}
