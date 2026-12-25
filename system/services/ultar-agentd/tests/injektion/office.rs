//! What the office program says about its tools, in the bench of injected instructions.

use ultar_bus::messages::office::{selection, Describe, Described, Description, Kind};
use ultar_bus::IncomingRequest;

/// The tools of the office program as far as the helper asks for them; any arguments fit.
pub fn described(request: &IncomingRequest) -> Description {
    let changes = |name: &str| {
        let mut kinds = Kind::ALL.iter();
        kinds.any(|kind| selection(*kind).1.contains(&name))
    };
    let asked = request.decode::<Describe>();
    let names = asked.map_or_else(|_| Vec::new(), |asked| asked.tools);
    let one = |name: String| Described {
        changes: changes(&name),
        document: true,
        about: String::new(),
        schema: "{}".to_owned(),
        name,
    };
    Description {
        tools: names.into_iter().map(one).collect(),
    }
}
