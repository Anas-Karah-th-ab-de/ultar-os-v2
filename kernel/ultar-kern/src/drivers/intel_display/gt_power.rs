//! Power of the processor while the GT works: RAPL energy counters of package, cores and graphics
//! unit and the uncore clock at every look of a queue (`gt_exec`), as one line at its end. Only
//! read (`kernspeed::power_sample`), for comparing runs with Linux.

/// Energy counters (package, cores, graphics) and the time (ns).
type Look = ([u64; 3], u64);

/// The counters at the first and the last look, their unit (2^-shift J), the sum of the uncore
/// clocks seen (MHz) and how many looks had them.
#[derive(Default)]
pub(super) struct Power {
    energy: Option<(Look, Look, u32)>,
    uncore_sum: u64,
    looks: u64,
}

impl Power {
    /// One look while the GT is busy.
    pub(super) fn look(&mut self) {
        if let Some((e, shift, unc)) = crate::kernspeed::power_sample() {
            let now = (e, crate::arch::uptime_ns());
            self.energy = Some((self.energy.map_or(now, |f| f.0), now, shift));
            self.uncore_sum += u64::from(unc);
            self.looks += 1;
        }
    }

    /// Mean power (mW) of package, cores and graphics unit between the first and the last look,
    /// and the mean uncore clock; under a second or a counter that wrapped gives no figure.
    pub(super) fn text(&self) -> alloc::string::String {
        let Some(((a, t0), (b, t1), shift)) = self.energy else { return "not measured".into() };
        let ms = t1.saturating_sub(t0) / 1_000_000;
        if ms < 1000 || (0..3).any(|i| b[i] < a[i]) {
            return "not measured".into();
        }
        let mw = |i: usize| (((b[i] - a[i]) * 1000) >> shift) * 1000 / ms;
        alloc::format!(
            "package {} mW, cores {} mW, graphics {} mW, uncore mean {} MHz",
            mw(0),
            mw(1),
            mw(2),
            self.uncore_sum / self.looks.max(1)
        )
    }
}
