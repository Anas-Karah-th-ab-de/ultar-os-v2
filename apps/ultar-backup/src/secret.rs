//! The passphrase and the backup's key: never printed, overwritten when they go.

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

/// A text nobody but its use may see.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Keeps `text`.
    pub fn new(text: &str) -> Secret {
        Secret(text.to_owned())
    }

    /// The text, for its use.
    pub fn show(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_not_printed_and_comes_back_from_its_file() {
        let secret = Secret::new("drei Birnen");
        assert!(!format!("{secret:?}").contains("Birnen"));
        let text = serde_json::to_string(&secret).unwrap();
        assert_eq!(text, "\"drei Birnen\"");
        assert_eq!(serde_json::from_str::<Secret>(&text).unwrap(), secret);
    }
}
