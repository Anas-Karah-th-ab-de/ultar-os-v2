//! Per-app ids: stable for one app on one installation, unrelated between apps, and telling an
//! app nothing about the device code or the hardware (like Android's per-app id).

use crate::secret::Secret;

const LABEL: &str = "ultar-app-id-v1";

/// The id of app `app` (its package id) on this installation: 32 lower-case hex characters.
pub fn app_id(secret: &Secret, app: &str) -> String {
    secret.derive(LABEL, app.as_bytes())[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_per_app_and_separated() {
        let s = Secret::from_bytes([3; 32]);
        let a = app_id(&s, "org.ultar.files");
        assert_eq!(a, app_id(&s, "org.ultar.files"));
        assert_eq!(a.len(), 32);
        assert_ne!(a, app_id(&s, "org.ultar.camera"));
        assert_ne!(a, app_id(&Secret::from_bytes([4; 32]), "org.ultar.files"));
    }
}
