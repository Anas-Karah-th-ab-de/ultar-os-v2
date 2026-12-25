//! What this processor can do for a service.

/// `true` when it can run the cryptography of Graviola (the provider behind rustls). The list
/// is Graviola's own check at its start, which would otherwise stop the process; without it a
/// service does without encryption and says so.
///
/// * `x86_64`: `aes`, `pclmulqdq`, `bmi1`, `adx`, `avx`, `avx2` (about every one since 2014);
/// * `aarch64`: `neon`, `aes`, `pmull`, `sha2`;
/// * others: never.
pub fn runs_graviola() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::is_x86_feature_detected as has;
        has!("aes")
            && has!("pclmulqdq")
            && has!("bmi1")
            && has!("adx")
            && has!("avx")
            && has!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        use std::arch::is_aarch64_feature_detected as has;
        has!("neon") && has!("aes") && has!("pmull") && has!("sha2")
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}
