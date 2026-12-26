//! The manifest of a model pack (`<id>.modelpack.toml`), checked before anything is fetched.
//!
//! ```toml
//! format = "ultar-modelpack-v1"
//! id = "gross-2026.12"
//! tier = "gross"                 # klein | standard | gross | extra
//! version = "2026.12.1"
//! part_size = 1073741824         # bytes of every part but the last of a file
//!
//! [needs]
//! ram_mb = 30000                 # memory the device must have
//! gpu = "vulkan"                 # none | vulkan
//!
//! [name]                         # shown by the setup, Arabic first
//! ar = "…"
//! en = "Large: Qwen4 35B-A3B with fast drafting"
//! de = "…"
//!
//! [[file]]
//! role = "chat"                  # chat | mtp-subset | vision | vision-projector | stt
//!                                # mtp-subset: `<chat name>.mtp-vocab` (ultar-llm, src/infer.rs)
//! name = "Qwen4-35B-A3B-UD-Q4_K_XL.gguf"
//! size = 22123456789
//! sha256 = "…"                   # of the whole file
//! licence = "Apache-2.0"
//! parts = ["…", "…"]             # SHA-256 of each part, in order; the part's file is named so
//! ```

use crate::Error;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The format line every manifest starts with.
pub const FORMAT: &str = "ultar-modelpack-v1";
/// The file name ending of a manifest; its signature is the same name plus `.sig`.
pub const SUFFIX: &str = ".modelpack.toml";
/// Longest manifest read.
pub const MAX_MANIFEST: u64 = 256 * 1024;
/// Most files in one pack.
pub const MAX_FILES: usize = 16;
/// Largest file in a pack (64 GiB).
pub const MAX_FILE: u64 = 64 << 30;
/// Smallest and largest part size (64 MiB … 1.5 GiB: one part is one release asset, which may
/// not exceed 2 GiB).
pub const MIN_PART: u64 = 64 << 20;
/// See [`MIN_PART`].
pub const MAX_PART: u64 = 3 << 29;

/// The size class of a pack: which devices it is meant for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tier {
    /// Phones and small PCs (up to about 8 GB memory): short answers, simple commands.
    Klein,
    /// PCs with 16 GB: several steps in a row.
    Standard,
    /// PCs with 32 GB and a graphics unit (Beelink): long tasks, the code workshop.
    Gross,
    /// An addition to an installed pack (sight, a larger recogniser); never the only pack.
    Extra,
}

impl Tier {
    /// Stable id (catalogue key `setup.models.tier.<id>`).
    pub fn id(self) -> &'static str {
        match self {
            Tier::Klein => "klein",
            Tier::Standard => "standard",
            Tier::Gross => "gross",
            Tier::Extra => "extra",
        }
    }
}

/// What a file of a pack is for; it decides where the file goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// The helper's language model (GGUF), read by `ultar-llm`.
    Chat,
    /// The vocabulary subset of the MTP drafting of `ultar-infer`, `<chat name>.mtp-vocab` next
    /// to the chat model.
    MtpSubset,
    /// A model that sees images (GGUF).
    Vision,
    /// Its image projector (`mmproj-…gguf`), next to it.
    VisionProjector,
    /// A speech-to-text model of whisper (`ggml-<name>.bin`), read by `ultar-voiced`.
    Stt,
    /// The same model translated for the NPU (`whisper-<name>-{enc,kv,dec}.blob`, its
    /// `whisper-<name>.json` and `whisper-<name>-vocab.json`; `tools/npu/whisper.py`), read by
    /// `ultar-voiced` before the GGML file when the device has an NPU.
    SttNpu,
}

impl Role {
    /// The folder below the model root the file goes into.
    pub fn folder(self) -> &'static str {
        match self {
            Role::Chat | Role::MtpSubset | Role::Vision | Role::VisionProjector => "llm",
            Role::Stt => "voice",
            Role::SttNpu => "voice/npu",
        }
    }

    /// Whether `name` is a file name this role may have (no other kinds of files land).
    fn accepts(self, name: &str) -> bool {
        match self {
            Role::Chat | Role::Vision => name.ends_with(".gguf") && !name.starts_with("mmproj"),
            Role::VisionProjector => name.starts_with("mmproj") && name.ends_with(".gguf"),
            Role::MtpSubset => name.ends_with(".gguf.mtp-vocab"),
            Role::Stt => {
                name.starts_with("ggml-")
                    && name.ends_with(".bin")
                    && crate::manifest::STT_NAMES
                        .iter()
                        .any(|n| name == format!("ggml-{n}.bin"))
            }
            Role::SttNpu => STT_NAMES.iter().any(|n| {
                STT_NPU_FILES
                    .iter()
                    .any(|s| name == format!("whisper-{n}{s}"))
            }),
        }
    }
}

/// The whisper models `ultar-voiced` knows (`ultar-voiced/src/models.rs`, `KNOWN`).
pub const STT_NAMES: [&str; 4] = ["tiny", "base", "small", "medium"];

/// The files of a whisper model for the NPU (`ultar-voiced/src/models.rs`, `NPU_FILES`).
pub const STT_NPU_FILES: [&str; 5] = ["-enc.blob", "-kv.blob", "-dec.blob", ".json", "-vocab.json"];

/// What a device needs for the pack.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// Memory in megabytes.
    pub ram_mb: u64,
    /// A graphics unit with Vulkan (`"vulkan"`) or nothing (`"none"`, the default).
    #[serde(default)]
    pub gpu: Option<String>,
}

/// One file of the pack.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    /// What it is for.
    pub role: Role,
    /// Its file name at the destination (plain name, no folders).
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// SHA-256 of the whole file (64 lowercase hex).
    pub sha256: String,
    /// Its licence (SPDX), shown by the setup.
    pub licence: String,
    /// SHA-256 of each part in order; the part's file in the source is named so.
    pub parts: Vec<String>,
}

impl FileEntry {
    /// Size of part `i` (all but the last are `part_size`).
    pub fn part_len(&self, i: usize, part_size: u64) -> u64 {
        let start = part_size.saturating_mul(i as u64);
        self.size.saturating_sub(start).min(part_size)
    }
}

/// A checked manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// [`FORMAT`].
    pub format: String,
    /// Stable id of the pack (also its file name before [`SUFFIX`]).
    pub id: String,
    /// Size class.
    pub tier: Tier,
    /// Version (numbers and dots).
    pub version: String,
    /// Bytes of every part but the last.
    pub part_size: u64,
    /// What a device needs.
    pub needs: Needs,
    /// Its name per language (`ar`, `en` required).
    pub name: BTreeMap<String, String>,
    /// The files.
    #[serde(rename = "file")]
    pub files: Vec<FileEntry>,
}

/// Whether `s` is 64 lowercase hex digits.
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `name` is a plain file name: starts with a letter or digit, only letters, digits,
/// `.`, `_`, `-`, no `..`, at most 128 bytes.
pub fn plain_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.first().is_some_and(|c| c.is_ascii_alphanumeric())
        && b.len() <= 128
        && !name.contains("..")
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

impl Manifest {
    /// Parses and checks a manifest body.
    pub fn parse(body: &str) -> Result<Manifest, Error> {
        let m: Manifest = toml::from_str(body).map_err(|e| Error::BadManifest(e.to_string()))?;
        m.check()?;
        Ok(m)
    }

    /// Every rule a manifest must keep; the first broken one is the error.
    fn check(&self) -> Result<(), Error> {
        let bad = |r: &str| Err(Error::BadManifest(r.to_owned()));
        if self.format != FORMAT {
            return bad("unknown format");
        }
        if !plain_name(&self.id) || self.id.ends_with(".sig") {
            return bad("id is not a plain name");
        }
        if self.version.is_empty()
            || !self
                .version
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'.')
        {
            return bad("version must be numbers and dots");
        }
        if !(MIN_PART..=MAX_PART).contains(&self.part_size) {
            return bad("part size out of range");
        }
        match self.needs.gpu.as_deref() {
            None | Some("none") | Some("vulkan") => {}
            Some(_) => return bad("unknown graphics need"),
        }
        if !self.name.contains_key("ar") || !self.name.contains_key("en") {
            return bad("name needs ar and en");
        }
        self.check_files()
    }

    /// The rules for the files of the pack.
    fn check_files(&self) -> Result<(), Error> {
        let bad = |r: &str| Err(Error::BadManifest(r.to_owned()));
        if self.files.is_empty() || self.files.len() > MAX_FILES {
            return bad("number of files out of range");
        }
        let mut seen = std::collections::BTreeSet::new();
        for f in &self.files {
            if !plain_name(&f.name) || !f.role.accepts(&f.name) {
                return bad("file name does not fit its role");
            }
            if !seen.insert((f.role.folder(), f.name.as_str())) {
                return bad("file named twice");
            }
            if f.size == 0 || f.size > MAX_FILE {
                return bad("file size out of range");
            }
            if !is_sha256(&f.sha256) || f.licence.trim().is_empty() {
                return bad("file needs sha256 and licence");
            }
            let count = f.size.div_ceil(self.part_size);
            if f.parts.len() as u64 != count || !f.parts.iter().all(|p| is_sha256(p)) {
                return bad("parts do not cover the file");
            }
        }
        let chat = self.files.iter().filter(|f| f.role == Role::Chat).count();
        if self.tier != Tier::Extra && chat != 1 {
            return bad("a pack other than extra has exactly one chat model");
        }
        let chat_name = self
            .files
            .iter()
            .find(|f| f.role == Role::Chat)
            .map(|f| &f.name);
        for f in self.files.iter().filter(|f| f.role == Role::MtpSubset) {
            // ultar-llm looks for `<model>.mtp-vocab` next to the model (src/infer.rs)
            if chat_name.map(|c| format!("{c}.mtp-vocab")) != Some(f.name.clone()) {
                return bad("an MTP subset is named after its chat model");
            }
        }
        Ok(())
    }

    /// All bytes of the pack.
    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// The licences of its files, once each.
    pub fn licences(&self) -> String {
        let mut all: Vec<&str> = Vec::new();
        for file in &self.files {
            if !all.contains(&file.licence.as_str()) {
                all.push(&file.licence);
            }
        }
        all.join(", ")
    }

    /// The name in `lang`, else English.
    pub fn name_in(&self, lang: &str) -> &str {
        self.name
            .get(lang)
            .or_else(|| self.name.get("en"))
            .map(String::as_str)
            .unwrap_or(&self.id)
    }

    /// Whether the device needs a graphics unit with Vulkan for it.
    pub fn needs_vulkan(&self) -> bool {
        self.needs.gpu.as_deref() == Some("vulkan")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample(size: u64, part: u64) -> String {
        let n = size.div_ceil(part);
        let parts: Vec<String> = (0..n).map(|i| format!("\"{:064x}\"", i + 1)).collect();
        format!(
            r#"format = "ultar-modelpack-v1"
id = "klein-2026.12"
tier = "klein"
version = "2026.12.1"
part_size = {part}
[needs]
ram_mb = 3000
[name]
ar = "s-ar"
en = "Small"
[[file]]
role = "chat"
name = "Qwen3-1.7B-Q4_K_M.gguf"
size = {size}
sha256 = "{:064x}"
licence = "Apache-2.0"
parts = [{}]
"#,
            7,
            parts.join(",")
        )
    }

    #[test]
    fn a_good_manifest_parses() {
        let m = Manifest::parse(&sample(3 * MIN_PART + 5, MIN_PART)).unwrap();
        assert_eq!(m.tier, Tier::Klein);
        assert_eq!(m.files[0].parts.len(), 4);
        assert_eq!(m.files[0].part_len(3, m.part_size), 5);
        assert_eq!(m.files[0].part_len(0, m.part_size), MIN_PART);
        assert_eq!(m.name_in("de"), "Small");
        assert!(!m.needs_vulkan());
    }

    #[test]
    fn rules_refuse_what_does_not_fit() {
        let good = sample(2 * MIN_PART, MIN_PART);
        let cases = [
            good.replace("ultar-modelpack-v1", "ultar-modelpack-v2"),
            good.replace("klein-2026.12", "../etc"),
            good.replace("Qwen3-1.7B-Q4_K_M.gguf", "evil.sh"),
            good.replace("Qwen3-1.7B-Q4_K_M.gguf", "../x.gguf"),
            good.replace(&format!("part_size = {MIN_PART}"), "part_size = 1024"),
            good.replace("Apache-2.0", " "),
            good.replace("ram_mb = 3000", "ram_mb = 3000\ngpu = \"cuda\""),
            good.replace("ar = \"s-ar\"\n", ""),
            good.replace("2026.12.1", "1.0-beta"),
            good.replace("tier = \"klein\"", "tier = \"huge\""),
            good.replace("licence", "license"),
        ];
        for (i, c) in cases.iter().enumerate() {
            assert!(Manifest::parse(c).is_err(), "case {i} must be refused");
        }
        // one part too few
        let short = sample(2 * MIN_PART, MIN_PART).replace(&format!(",\"{:064x}\"", 2), "");
        assert!(Manifest::parse(&short).is_err());
    }

    #[test]
    fn stt_files_are_only_known_whisper_models() {
        assert!(Role::Stt.accepts("ggml-small.bin"));
        assert!(!Role::Stt.accepts("ggml-evil.bin"));
        assert!(!Role::Chat.accepts("mmproj-x.gguf"));
        assert!(Role::VisionProjector.accepts("mmproj-x.gguf"));
        assert_eq!(Role::Stt.folder(), "voice");
        assert_eq!(Role::SttNpu.folder(), "voice/npu");
        assert!(Role::SttNpu.accepts("whisper-small-dec.blob"));
        assert!(Role::SttNpu.accepts("whisper-base-vocab.json"));
        assert!(!Role::SttNpu.accepts("whisper-evil-dec.blob"));
        assert!(!Role::SttNpu.accepts("ggml-small.bin"));
        assert!(!Role::Stt.accepts("whisper-small-dec.blob"));
        assert_eq!(Role::MtpSubset.folder(), "llm");
        assert!(Role::MtpSubset.accepts("m.gguf.mtp-vocab"));
        assert!(!Role::MtpSubset.accepts("m.bin"));
    }
}
