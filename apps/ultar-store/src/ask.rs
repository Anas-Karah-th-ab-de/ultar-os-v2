//! The helper's question to the Store's background service (`store.search`, OFFEN-PLAN 5.5a):
//! which apps of the signed catalogue fit some words. The service answers from the catalogue it
//! has loaded for the update check; a question loads nothing and changes nothing.

use crate::catalog::Catalog;
use crate::search::search;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::store::{
    words_ok, Found, Search, SearchReply, ERROR_NO_CATALOG, ERROR_WORDS, MAX_FOUND, MAX_TEXT,
    SERVICE,
};
use ultar_bus::{BusError, Call, Client, ErrorCode, IncomingRequest};
use ultar_i18n::Lang;

/// The catalogue the service loaded last (`None`: none yet).
pub type Shared = Arc<Mutex<Option<Catalog>>>;

/// How long the answering waits before it looks whether the bus is still there.
const ROUND: Duration = Duration::from_secs(60);

fn short(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

/// The apps of `catalog` that fit `words`, best first, in `lang`; an `ERROR_…` code when there
/// is nothing to look in or for.
pub fn found(catalog: Option<&Catalog>, words: &str, lang: Lang) -> Result<SearchReply, u32> {
    if !words_ok(words) {
        return Err(ERROR_WORDS);
    }
    let hits = search(catalog.ok_or(ERROR_NO_CATALOG)?, words);
    let apps = hits.iter().take(MAX_FOUND).map(|hit| Found {
        id: hit.app.id.clone(),
        name: short(hit.app.name.text(lang)),
        summary: short(hit.app.summary.text(lang)),
        publisher: short(&hit.app.publisher),
    });
    Ok(SearchReply {
        apps: apps.collect(),
    })
}

fn answer(request: IncomingRequest, catalog: &Shared, lang: Lang) {
    let _ = if request.method() != Search::METHOD {
        request.fail(ErrorCode::UnknownMethod)
    } else if let Ok(ask) = request.decode::<Search>() {
        let held = catalog.lock().unwrap_or_else(|poison| poison.into_inner());
        match found(held.as_ref(), &ask.words, lang) {
            Ok(reply) => request.reply(&reply),
            Err(code) => request.fail(ErrorCode::Service(code)),
        }
    } else {
        request.fail(ErrorCode::BadPayload)
    };
}

/// Answers the helper's questions in a thread of its own as long as the bus is there. A bus
/// that does not let the Store offer the service only takes the search away.
pub fn serve(client: Client, catalog: Shared, lang: Lang) {
    let _ = std::thread::Builder::new()
        .name("store-ask".into())
        .spawn(move || {
            let Ok(endpoint) = client.register(SERVICE) else {
                eprintln!("ultar-store: the bus does not let it offer '{SERVICE}'");
                return;
            };
            loop {
                match endpoint.recv_timeout(ROUND) {
                    Ok(request) => answer(request, &catalog, lang),
                    Err(BusError::Timeout) if client.is_connected() => {}
                    Err(_) => return,
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalogue the tests of the Store use, as the source hands it over.
    fn catalog() -> Catalog {
        Catalog::parse(crate::SAMPLE_CATALOG).unwrap()
    }

    #[test]
    fn the_helper_gets_the_apps_that_fit_and_a_reason_when_there_is_none() {
        let catalog = catalog();
        let app = &catalog.apps[0];
        let all = found(Some(&catalog), &app.name.en, Lang::En).unwrap().apps;
        assert_eq!((&all[0].id, &all[0].name), (&app.id, &app.name.en));
        assert!(all.len() <= MAX_FOUND);
        // any catalogue language finds it; the name comes in the person's
        let arabic = found(Some(&catalog), &app.name.ar, Lang::En).unwrap().apps;
        assert!(arabic
            .iter()
            .any(|a| a.id == app.id && a.name == app.name.en));
        let none = found(Some(&catalog), "qqqqzz", Lang::En).unwrap();
        assert!(none.apps.is_empty());
        assert_eq!(found(Some(&catalog), " ", Lang::En), Err(ERROR_WORDS));
        assert_eq!(found(None, "table", Lang::En), Err(ERROR_NO_CATALOG));
    }
}
