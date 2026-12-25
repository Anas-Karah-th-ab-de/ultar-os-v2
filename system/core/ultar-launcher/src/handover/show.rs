//! `launcher.show_file`: "Show in folder" of an app that keeps files in the person's areas itself (the browser's
//! downloads). The app names the file; the launcher checks that it lies in an area the app has, is a plain file
//! and is there – every name opened without following a link – and answers with the address that starts Files in
//! its folder with the file selected. The address is made anew from the checked names, never the app's own text.

use super::*;

impl Handover {
    /// The address for Files that shows the file `text` names, when it lies in one of `areas` (name, writable).
    pub(crate) fn show_address(
        &self,
        text: &str,
        areas: &[(String, bool)],
    ) -> Result<String, Refusal> {
        let root = self.areas.as_ref().ok_or(Refusal::Invalid)?;
        let place = Place::parse(text, root).ok_or(Refusal::Invalid)?;
        if !areas.iter().any(|(name, _)| *name == place.area) {
            return Err(Refusal::Invalid);
        }
        self.existing(&place, OFlags::RDONLY)?;
        let mut address = format!("files://{}", place.area);
        for name in place.folders.iter().chain([&place.name]) {
            address.push('/');
            address.push_str(&percent_encode(name));
        }
        Ok(address + "?action=show")
    }
}
