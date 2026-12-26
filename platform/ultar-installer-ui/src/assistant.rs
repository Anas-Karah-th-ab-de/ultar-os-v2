//! The component "Assistant" of step 8 and its two pages (boards InstallerModelTier,
//! InstallerModelSource; ADR adr-modellpakete §7, OFFEN-PLAN 5.14c): the size of the language
//! model with how each fits this device (a size that does not fit is shown disabled with the
//! reason; the best one is preselected), voice control "Hey KM", and where the model comes from –
//! the installation stick (`ultar-models/`, no network), the Ultar server after the first start,
//! or later. Nothing is loaded in the installer: the choice goes into
//! `/data/ultar/install/selection.toml` (`[models]`), and the model-pack service sets it up at the
//! first start, checking the signature of every pack whatever its source.

use crate::engine::answers::Answers;
use std::fmt::Write as _;
use std::path::Path;
pub use ultar_modelpack::Fit;

/// Where the device's trusted keys lie (the same the model-pack service checks against).
pub const TRUSTED_KEYS: &str = "/etc/ultar/trusted-keys";
/// Where the live system mounts drives (the installation stick among them).
pub const MEDIA: &str = "/media";

/// A pack found on a stick, as the tier page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedPack {
    /// Its id (data).
    pub id: String,
    /// Its name in the installer's language (data).
    pub name: String,
    /// Its tier id (`klein`, `standard`, `gross`).
    pub tier: String,
    /// Bytes of its files.
    pub size: u64,
    /// How it fits this device.
    pub fit: Fit,
}

impl OfferedPack {
    /// Whether it can be chosen.
    pub fn fits(&self) -> bool {
        matches!(self.fit, Fit::Fits { .. })
    }
}

/// Where the model comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelSource {
    /// The installation stick's `ultar-models/` (no network).
    Stick,
    /// The Ultar server, at the first connection after the installation.
    #[default]
    Server,
    /// Later, in Settings › Assistant; until then the helper answers from the handbook.
    Later,
}

impl ModelSource {
    /// Board order.
    pub const ALL: [ModelSource; 3] = [ModelSource::Stick, ModelSource::Server, ModelSource::Later];

    /// The value in `selection.toml` (`source = stick|net|later`, ADR §7).
    pub fn id(self) -> &'static str {
        match self {
            ModelSource::Stick => "stick",
            ModelSource::Server => "net",
            ModelSource::Later => "later",
        }
    }
}

/// The two pages of the component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantPage {
    /// The size of the model.
    Tier,
    /// Where it comes from.
    Source,
}

/// What was found and chosen for the assistant.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AssistantSetup {
    /// The packs on the installation stick (signed by a trusted key), in tier order.
    pub packs: Vec<OfferedPack>,
    /// Memory of the device in megabytes.
    pub ram_mb: u64,
    /// The device has a graphics unit with Vulkan.
    pub vulkan: bool,
    /// The pack the person chose (`None`: the best one that fits).
    pub chosen: Option<String>,
    /// Voice control "Hey KM" (adds the voice model).
    pub voice: bool,
    /// Where the model comes from.
    pub source: ModelSource,
    /// The page shown within step 8 (`None`: the component list).
    pub page: Option<AssistantPage>,
}

impl AssistantSetup {
    /// The packs `found` on the stick for a device with `ram_mb`, `vulkan` and `free` bytes (the
    /// largest disk; the data partition is planned later). The stick is the source where it
    /// holds a pack that fits; otherwise the server.
    pub fn new(found: Vec<OfferedPack>, ram_mb: u64, vulkan: bool) -> AssistantSetup {
        let packs: Vec<OfferedPack> = found
            .into_iter()
            .filter(|p| p.fit != Fit::Addition)
            .collect();
        let source = if packs.iter().any(OfferedPack::fits) {
            ModelSource::Stick
        } else {
            ModelSource::Server
        };
        AssistantSetup {
            packs,
            ram_mb,
            vulkan,
            voice: true,
            source,
            ..AssistantSetup::default()
        }
    }

    /// Looks for signed packs below `media` (`<stick>/ultar-models/`, one level) and measures
    /// the device; `free` is the space the data partition can get. `lang` names the packs.
    pub fn discover(media: &Path, trusted: &Path, free: u64, lang: &str) -> AssistantSetup {
        let (found, _bad) = ultar_modelpack::source::find(media, trusted);
        let ram_mb = ultar_hal_system::memory_total_mb();
        let vulkan = ultar_hal_system::render_node_present();
        let gpu = if vulkan {
            ultar_modelpack::Gpu::Vulkan
        } else {
            ultar_modelpack::Gpu::None
        };
        let device = ultar_modelpack::Device { ram_mb, gpu, free };
        let manifests: Vec<_> = found.iter().map(|f| f.manifest.clone()).collect();
        let fits = ultar_modelpack::choose(&device, &manifests);
        let mut packs: Vec<OfferedPack> = manifests
            .iter()
            .zip(fits)
            .map(|(m, fit)| OfferedPack {
                id: m.id.clone(),
                name: m.name_in(lang).to_owned(),
                tier: m.tier.id().to_owned(),
                size: m.total_size(),
                fit,
            })
            .collect();
        packs.sort_by_key(|p| p.size);
        packs.dedup_by(|a, b| a.id == b.id);
        AssistantSetup::new(packs, ram_mb, vulkan)
    }

    /// The pack that would be set up: the chosen one, else the best that fits.
    pub fn choice(&self) -> Option<&OfferedPack> {
        let chosen = self.chosen.as_deref();
        let by_choice = chosen.and_then(|c| self.packs.iter().find(|p| p.id == c && p.fits()));
        let best = || {
            let mut fit = self.packs.iter().filter(|p| p.fits());
            let best = self
                .packs
                .iter()
                .find(|p| p.fit == Fit::Fits { best: true });
            best.or_else(|| fit.next())
        };
        by_choice.or_else(best)
    }

    /// Chooses pack `i`; `false` when it does not fit (nothing changes).
    pub fn choose(&mut self, i: usize) -> bool {
        match self.packs.get(i) {
            Some(p) if p.fits() => {
                self.chosen = Some(p.id.clone());
                true
            }
            _ => false,
        }
    }

    /// Whether the pack comes from the installation stick: the first start needs the stick once more.
    pub fn from_stick(&self) -> bool {
        self.source == ModelSource::Stick && self.choice().is_some()
    }

    /// The sources the source page offers: the stick only where it holds the chosen pack.
    pub fn sources(&self) -> Vec<ModelSource> {
        let stick = self.choice().is_some();
        ModelSource::ALL
            .into_iter()
            .filter(|s| *s != ModelSource::Stick || stick)
            .collect()
    }

    /// Chooses source `i` of [`Self::sources`]; `false` when there is none.
    pub fn choose_source(&mut self, i: usize) -> bool {
        match self.sources().get(i) {
            Some(s) => {
                self.source = *s;
                true
            }
            None => false,
        }
    }

    /// The first page after the component list: the sizes when the stick holds packs, else
    /// straight to the source.
    pub fn first_page(&self) -> AssistantPage {
        if self.packs.is_empty() {
            AssistantPage::Source
        } else {
            AssistantPage::Tier
        }
    }

    /// The `[models]` table of `selection.toml`.
    pub fn record(&self) -> Vec<(&'static str, String)> {
        let source = if self.source == ModelSource::Stick && self.choice().is_none() {
            ModelSource::Server
        } else {
            self.source
        };
        let pack = self.choice().map_or_else(String::new, |p| p.id.clone());
        vec![
            ("models_pack", pack),
            ("models_source", source.id().to_owned()),
            ("models_voice", self.voice.to_string()),
        ]
    }
}

/// The `[models]` table (ADR adr-modellpakete §7): the pack chosen for the assistant and where
/// it comes from; the model-pack service sets it up at the first start (the stick's packs
/// without network) and checks every signature itself. Only with the component "assistant".
pub fn selection_models(a: &Answers, out: &mut String) {
    let chosen = a
        .get("components")
        .unwrap_or("")
        .split(',')
        .any(|c| c == "assistant");
    let source = match a.get("models_source") {
        Some(s @ ("stick" | "net" | "later")) => s,
        _ => return,
    };
    if !chosen {
        return;
    }
    // a pack id is plain (letters, digits, `.`, `-`, `_`): anything else is left out
    let plain = |id: &str| {
        id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    };
    let pack = a.get("models_pack").filter(|p| plain(p)).unwrap_or("");
    let voice = a.get("models_voice") == Some("true");
    let _ = writeln!(out, "\n[models]");
    let _ = writeln!(out, "pack = \"{pack}\"");
    let _ = writeln!(out, "source = \"{source}\"");
    let _ = writeln!(out, "voice = {voice}");
}
