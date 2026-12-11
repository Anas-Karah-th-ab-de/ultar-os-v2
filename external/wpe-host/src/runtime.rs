//! What the host reads from the device before WebKit starts.

/// The memory a page process may use, in MiB, from the text of `/proc/meminfo`: two fifths of
/// the device's memory, at least 192 and at most 2048. Above it WebKit ends the page process
/// (the tab shows that the page crashed) instead of the kernel ending something at random. On
/// the TV box with 1 GiB that is about 400 MiB. 0 (no limit) when the text names no total.
pub fn page_memory_limit_mb(meminfo: &str) -> u32 {
    let total_kb = meminfo.lines().find_map(|line| {
        let rest = line.strip_prefix("MemTotal:")?;
        rest.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()
    });
    match total_kb {
        Some(kb) if kb > 0 => (kb / 1024 * 2 / 5).clamp(192, 2048) as u32,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_limit_follows_the_memory_of_the_device() {
        let box_1g = "MemTotal:         1018772 kB\nMemFree:          412345 kB\n";
        assert_eq!(page_memory_limit_mb(box_1g), 397);
        assert_eq!(
            page_memory_limit_mb("MemTotal: 262144 kB\n"),
            192,
            "never below 192"
        );
        assert_eq!(
            page_memory_limit_mb("MemTotal: 16384000 kB\n"),
            2048,
            "never above 2048"
        );
        assert_eq!(page_memory_limit_mb(""), 0);
        assert_eq!(page_memory_limit_mb("MemTotal: many kB\n"), 0);
        assert_eq!(page_memory_limit_mb("MemFree: 5 kB\n"), 0);
    }
}
