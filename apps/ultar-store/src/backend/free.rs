//! "Not enough space": what can be freed and freeing it – the launcher's own leftovers
//! (`launcher.free_items`, `launcher.free`), the cache folders of apps that do not run
//! (`launcher.cache_items`, `launcher.cache_free`) and the Store's own loaded package files
//! ([`crate::pkgcache`]).

use super::SystemBackend;
use crate::action::{Command, StoreEvent};
use crate::error::{BackendError, StoreError};
use crate::pkgcache;
use crate::space;
use crate::state::FreeEntry;
use std::time::SystemTime;
use ultar_bus::messages::launcher;

impl SystemBackend {
    /// The list: one line per kind the launcher can free itself (leftovers of
    /// installations), then the Store's own line when its folder holds loaded packages.
    /// An unreachable launcher lists nothing and names no numbers – the Store's own line
    /// needs no launcher. Freeing has exactly the launcher's items of the chosen kinds
    /// freed and empties the Store's folder when its line was chosen; afterwards the
    /// blocked installation is tried again. A failure is reported as it is and nothing is
    /// claimed as freed.
    pub(super) fn run_free_space(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        match cmd {
            Command::FreeItems { needs, .. } => {
                let (mut lines, required, available) = match self.call(&launcher::FreeItems {}) {
                    Ok(reply) => (
                        space::entries(&reply.items),
                        space::required(needs, reply.reserve),
                        reply.available,
                    ),
                    Err(_) => (Vec::new(), None, None),
                };
                lines.extend(self.caches_line());
                lines.extend(self.own_packages_line());
                send(StoreEvent::FreeItems(lines, required, available));
            }
            Command::Free { ids, resume } => match self.free_chosen(&ids) {
                Ok(freed) => send(StoreEvent::Freed {
                    freed,
                    resumed: resume,
                }),
                Err(e) => send(StoreEvent::OperationDone {
                    app: resume.unwrap_or_default(),
                    result: Err(StoreError::Backend(e)),
                }),
            },
            _ => {}
        }
    }

    /// The line of the apps' cache folders ("Temporary files"): the launcher's sum. A launcher
    /// that has no such call, or no cache to name, gives no line.
    fn caches_line(&self) -> Option<FreeEntry> {
        let items = self.call(&launcher::CacheItems {}).ok()?.items;
        space::caches(&items)
    }

    /// The Store's line of the list: the bytes of its loaded package files, without the
    /// package the blocked installation waits with.
    fn own_packages_line(&self) -> Option<FreeEntry> {
        let dir = self.package_cache.as_deref()?;
        let keep = self.blocked_package().clone();
        let bytes = pkgcache::listed(dir, keep.as_deref(), SystemTime::now())?;
        Some(FreeEntry {
            id: pkgcache::ENTRY_ID.to_string(),
            size: Some(bytes),
            selected: true,
        })
    }

    /// Frees the chosen lines; answers the bytes that went. The launcher comes first: when
    /// it fails, the Store's folder is not touched either. The launcher is not asked when
    /// only the Store's own line was chosen.
    fn free_chosen(&self, ids: &[String]) -> Result<u64, BackendError> {
        let own = ids.iter().any(|id| id == pkgcache::ENTRY_ID);
        let caches = ids.iter().any(|id| id == space::CACHES_ID);
        let mut freed = 0u64;
        if ids.len() > usize::from(own) + usize::from(caches) || ids.is_empty() {
            let listed = self.call(&launcher::FreeItems {})?;
            let items = space::chosen(listed.items, ids);
            freed = self.call(&launcher::Free { items })?.freed;
        }
        if caches {
            let listed = self.call(&launcher::CacheItems {})?.items;
            let apps = listed.into_iter().map(|item| item.app).collect();
            let gone = self.call(&launcher::CacheFree { apps })?.freed;
            freed = freed.saturating_add(gone);
        }
        if let (true, Some(dir)) = (own, self.package_cache.as_deref()) {
            let keep = self.blocked_package().clone();
            let gone = pkgcache::clear(dir, keep.as_deref(), SystemTime::now());
            freed = freed.saturating_add(gone);
        }
        Ok(freed)
    }
}
