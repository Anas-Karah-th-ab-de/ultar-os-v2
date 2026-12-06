//! Rule `dma`: kernel drivers take device memory only from the IOMMU (OFFEN-PLAN 7.12).
//!
//! Every buffer a device may reach comes from `iommu::dma_alloc` (entered in the device's own
//! domain) and goes back through `iommu::dma_free` (out of the domain and the IOTLB invalidated
//! before the allocator gets the pages, held when a unit does not confirm). A driver that calls the
//! page allocator directly (`mem::alloc_pages`, `mem::free_run` …) either hands the device memory
//! outside its domain or frees pages the device can still reach. Memory only the CPU touches
//! (a picture compressed by the CPU, a page offered on purpose to test the isolation) is allowed
//! with a `// NOT-DMA:` comment that says why, at most three lines above the call.

use super::Rule;
use crate::finding::{Finding, Message};
use crate::msg::Key;
use crate::scan::{ident_at, path_sep_at, SourceFile};

/// The kernel's device drivers and device services.
const DRIVER_PREFIXES: [&str; 2] = [
    "kernel/ultar-kern/src/drivers/",
    "kernel/ultar-kern/src/svcdev/",
];

/// Functions of the page allocator (`kernel/ultar-kern/src/mem.rs`).
const RAW: [&str; 5] = [
    "alloc_pages",
    "alloc_page",
    "alloc_page_kernel",
    "free_run",
    "free_page",
];

/// Marker a justification comment must contain.
const MARKER: &str = "NOT-DMA:";

/// How many lines above the call the comment may start.
const WINDOW_LINES: u32 = 3;

/// Flags `mem::<allocator function>` in drivers without a `// NOT-DMA:` justification.
pub fn check(files: &[SourceFile]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for file in files.iter().filter(|f| f.is_under(&DRIVER_PREFIXES)) {
        for (i, token) in file.code.iter().enumerate() {
            if token.in_test || !ident_at(&file.code, i, "mem") || !path_sep_at(&file.code, i + 1) {
                continue;
            }
            let Some(name) = RAW.iter().find(|n| ident_at(&file.code, i + 3, n)) else {
                continue;
            };
            if is_justified(file, token.line) {
                continue;
            }
            let message = Message::new(Key::RawPages, &[name]);
            findings.push(Finding::error(Rule::Dma, &file.path, token.line, message));
        }
    }
    findings
}

fn is_justified(file: &SourceFile, line: u32) -> bool {
    let first = line.saturating_sub(WINDOW_LINES);
    file.comments
        .iter()
        .any(|c| c.end_line >= first && c.line <= line && c.text.contains(MARKER))
}
