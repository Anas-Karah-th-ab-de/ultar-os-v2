//! Names and symbols of the apps the shell has no table entry for: an app of the Store is named
//! and drawn as its signed catalogue says, a program from another system as its service says –
//! with the picture it brought, marked with the sign of the system it comes from.

use super::apps::{AppInfo, AppName, Category};
use ultar_bus::messages::foreign_symbol::MAX_EDGE;
use ultar_catalog::Catalog;
use ultar_i18n::Lang;
use ultar_ui::icon::{family, own, IconId};
use ultar_ui::widgets::Preview;

/// Prefix of the launcher's ids of programs from other systems (`foreign.deb-mousepad`).
const FOREIGN: &str = "foreign.";

/// Width, height and straight-alpha RGBA of a symbol.
pub type Pixels = (u16, u16, Vec<u8>);

/// What the service of the programs from other systems says about one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    /// The launcher's id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its name in other languages (language tag, name).
    pub names: Vec<(String, String)>,
    /// The picture it brought.
    pub pixels: Option<Pixels>,
}

/// The system a program comes from, as the word of its kind of package in the id.
fn package_kind(id: &str) -> Option<&str> {
    id.strip_prefix(FOREIGN)?.split('-').next()
}

/// The sign of the system the program `id` comes from (`None`: no program of another system).
pub fn origin(id: &str) -> Option<IconId> {
    Some(match package_kind(id)? {
        "exe" | "msi" => IconId::Windows,
        "apk" => IconId::Android,
        _ => IconId::Package,
    })
}

/// The sign of an app by its id alone: the family table, then the system it comes from.
pub fn sign(id: &str) -> Option<IconId> {
    let own = family::app_symbol(id).map(|(_, sign)| sign);
    own.or_else(|| origin(id))
}

/// A readable name made from an id nothing names yet: its last part, without the kind of
/// package of a program from another system.
pub fn name_of_id(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let short = match package_kind(id) {
        Some(kind) => last.strip_prefix(kind).map_or(last, |r| r.trim_start_matches('-')),
        None => last,
    };
    let mut name: String = short.chars().take(1).flat_map(char::to_uppercase).collect();
    name.extend(short.chars().skip(1));
    name
}

fn category(word: &str) -> Category {
    match word {
        "internet" => Category::Internet,
        "communication" => Category::Communication,
        "system" | "languages" => Category::System,
        _ => Category::Tools,
    }
}

impl Face {
    fn name(&self, lang: Lang) -> &str {
        let mut names = self.names.iter();
        let own = names.find(|(tag, name)| tag == lang.code() && !name.is_empty());
        own.map_or(self.name.as_str(), |(_, name)| name.as_str())
    }

    /// Its picture, kept in the toolkit; without one the sign of its system.
    fn icon(&self) -> IconId {
        let origin = origin(&self.id).unwrap_or(IconId::Package);
        let picture = self.pixels.as_ref().and_then(|(w, h, rgba)| {
            let fits = *w <= MAX_EDGE && *h <= MAX_EDGE;
            Preview::new((*w).into(), (*h).into(), rgba.clone()).filter(|_| fits)
        });
        picture.map_or(origin, |p| own::keep(&self.id, p, origin))
    }
}

/// Names and draws the apps of `catalog` that are no part of the base system.
pub fn dress(catalog: &mut [AppInfo], store: Option<&Catalog>, faces: &[Face], lang: Lang) {
    for app in catalog.iter_mut().filter(|a| !a.base) {
        let id = crate::ports::bus::launcher_id(&app.id).to_owned();
        let entry = store.and_then(|c| c.apps.iter().find(|e| e.id == id));
        if let Some(entry) = entry {
            app.name = AppName::Data(entry.name.text(lang).to_owned());
            app.category = Some(category(&entry.category));
            let mut signs = IconId::ALL.iter().copied();
            let listed = || signs.find(|i| i.name() == entry.icon);
            app.icon = sign(&app.id).or_else(listed).unwrap_or(IconId::Package);
        }
        if let Some(face) = faces.iter().find(|f| f.id == app.id) {
            app.name = AppName::Data(face.name(lang).to_owned());
            app.icon = face.icon();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::apps::from_launcher;

    const STORE: &str = "format_version = 1\n\n[[app]]\nid = \"acme.notes\"\ncategory = \"internet\"\nicon = \"book\"\npublisher = \"p\"\nsource = \"ultar\"\nversion = \"1.0.0\"\n[app.name]\nar = \"ملاحظات\"\nen = \"Notes\"\n[app.summary]\nar = \"s\"\nen = \"s\"\n[app.description]\nar = \"d\"\nen = \"d\"\n";

    fn face(id: &str, pixels: Option<Pixels>) -> Face {
        Face {
            id: id.into(),
            name: "Mousepad".into(),
            names: vec![("ar".into(), "مفكرة".into())],
            pixels,
        }
    }

    #[test]
    fn a_store_app_and_a_foreign_program_are_named_and_drawn_as_their_sources_say() {
        let ids = ["acme.notes", "foreign.deb-mousepad", "foreign.exe-paint-net", "org.ultar.files"];
        let ids: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
        let mut catalog = from_launcher(&ids);
        // before anybody answered: never the grid for what the id already tells
        assert_eq!(catalog[1].icon, IconId::Package);
        assert_eq!(catalog[1].name, AppName::Data("Mousepad".into()));
        assert_eq!(catalog[2].icon, IconId::Windows);
        assert_eq!(catalog[2].name, AppName::Data("Paint-net".into()));
        let store = ultar_catalog::Catalog::parse(STORE).unwrap();
        let faces = [face("foreign.deb-mousepad", Some((1, 1, vec![1, 2, 3, 255])))];
        dress(&mut catalog, Some(&store), &faces, Lang::Ar);
        assert_eq!(catalog[0].name, AppName::Data("ملاحظات".into()));
        assert_eq!((catalog[0].icon, catalog[0].category), (IconId::Book, Some(Category::Internet)));
        assert_eq!(catalog[1].name, AppName::Data("مفكرة".into()));
        assert!(matches!(catalog[1].icon, IconId::Own(_)), "{:?}", catalog[1].icon);
        assert_eq!(catalog[3].icon, IconId::Folder, "the base system keeps its own");
        dress(&mut catalog, Some(&store), &faces, Lang::En);
        assert_eq!(catalog[1].name, AppName::Data("Mousepad".into()));
        // a picture larger than any symbol is not taken
        let huge = [face("foreign.deb-mousepad", Some((200, 1, vec![0; 800])))];
        dress(&mut catalog, None, &huge, Lang::En);
        assert_eq!(catalog[1].icon, IconId::Package);
    }
}
