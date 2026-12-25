//! What the display service sets for the picture of an output (right `ui.output-config`): the
//! brightness of its display – the loop passes it to the backend – and the display's colours, which
//! every presented pixel goes through (`crate::colour`).

use super::{ClientId, State};
use crate::colour::ColourTable;
use std::collections::BTreeMap;
use ultar_surface::proto::{ErrorCode, OutputId, Request};

/// The settings of every output's picture.
#[derive(Debug, Default)]
pub struct Pictures {
    colours: BTreeMap<OutputId, ColourTable>,
    /// Brightness (permille) not yet passed on: the last wish for each output.
    brightness: BTreeMap<OutputId, u16>,
}

impl Pictures {
    /// The colours of an output's display, where it has some of its own.
    pub fn colours(&self, output: OutputId) -> Option<&ColourTable> {
        self.colours.get(&output)
    }

    /// The brightness to pass on now.
    pub(crate) fn take_brightness(&mut self) -> BTreeMap<OutputId, u16> {
        std::mem::take(&mut self.brightness)
    }

    /// Whether the loop has something to pass on.
    pub(crate) fn waiting(&self) -> bool {
        !self.brightness.is_empty()
    }
}

impl State {
    /// `ConfigureBrightness` or `ConfigureColour`. An output that left meanwhile is no error.
    pub(super) fn picture_request(
        &mut self,
        client: ClientId,
        r: Request,
    ) -> Result<(), ErrorCode> {
        self.require_output_config(client)?;
        // (outputs that are gone take their settings with them)
        let layout = &self.layout;
        let pictures = &mut self.session.manage.pictures;
        pictures.colours.retain(|id, _| layout.get(*id).is_some());
        match r {
            Request::ConfigureBrightness { output, permille } => {
                let settable = |d: &crate::backend::BackendOutput| d.picture.brightness.is_some();
                if layout.details.get(&output).is_some_and(settable) {
                    pictures.brightness.insert(output, permille);
                }
            }
            Request::ConfigureColour { output, map } if layout.get(output).is_some() => {
                match map {
                    Some(map) => pictures.colours.insert(output, ColourTable::new(&map)),
                    None => pictures.colours.remove(&output),
                };
                self.damage_all();
            }
            _ => {}
        }
        Ok(())
    }
}
