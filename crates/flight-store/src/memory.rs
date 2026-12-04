//! Flights kept in memory, for the first viewer: parsed in the process, natively or in the
//! browser, and gone when it ends.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use flight_import::dji::Keychains;
use flight_import::{ImportContext, ImportError, Needs};
use flight_model::FlightLog;
use sha2::{Digest, Sha256};

use crate::{
    BoxFuture, CatalogRow, Error, FlightId, FlightQuery, Imported, KeychainError, KeychainProvider,
    Pending, Reimport, Source,
};

pub struct MemoryBackend {
    keychains: Mutex<Arc<dyn KeychainProvider>>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    entries: BTreeMap<FlightId, Entry>,
}

struct Entry {
    source: Source,
    hash: [u8; 32],
    /// Fetched once, kept for the next imports
    keychains: Option<Keychains>,
    state: State,
}

enum State {
    Ready(Arc<FlightLog>),
    Pending(Pending),
}

impl MemoryBackend {
    pub fn new(keychains: impl KeychainProvider + 'static) -> Self {
        MemoryBackend {
            keychains: Mutex::new(Arc::new(keychains)),
            inner: Mutex::default(),
        }
    }

    /// Changes the provider, when the user sets a key: then `reimport(Reimport::Pending)`
    pub fn set_keychains(&self, keychains: impl KeychainProvider + 'static) {
        *self
            .keychains
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(keychains);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while holding the lock leaves the map as it was before the change
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Imports a source, with the keychains already known if any: the new state, and the
    /// keychains to keep
    async fn run(
        &self,
        source: &Source,
        known: Option<Keychains>,
    ) -> Result<(State, Option<Keychains>), Error> {
        let head = &source.bytes[..source.bytes.len().min(4096)];
        let importer = flight_import::importer_for(&source.name, head)
            .ok_or_else(|| Error::UnknownFormat(source.name.clone()))?;
        let parse = |error: ImportError| Error::Parse {
            name: source.name.clone(),
            message: error.to_string(),
        };

        let keychains = match known {
            Some(keychains) => Some(keychains),
            None => match importer.needs(&source.bytes).map_err(parse)? {
                Needs::Keychains(requests) => {
                    // Cloned out of the lock, which isn't held while waiting on the network
                    let provider = Arc::clone(
                        &self
                            .keychains
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                    match provider.fetch(&requests).await {
                        Ok(keychains) => Some(keychains),
                        Err(KeychainError::NoKey) => {
                            return Ok((State::Pending(Pending::NoKey), None))
                        }
                        Err(KeychainError::Api(message)) => {
                            return Ok((State::Pending(Pending::Keychains(message)), None))
                        }
                    }
                }
                _ => None,
            },
        };
        let ctx = ImportContext {
            keychains: keychains.clone(),
        };
        let log = importer.import(&source.bytes, &ctx).map_err(parse)?;
        Ok((State::Ready(Arc::new(log)), keychains))
    }

    fn imported(id: FlightId, state: &State) -> Imported {
        match state {
            State::Ready(_) => Imported::Done { flight: id },
            State::Pending(reason) => Imported::Pending {
                flight: id,
                reason: reason.clone(),
            },
        }
    }
}

impl crate::Backend for MemoryBackend {
    fn import(&self, source: Source) -> BoxFuture<'_, Result<Imported, Error>> {
        Box::pin(async move {
            let hash: [u8; 32] = Sha256::digest(&source.bytes).into();
            if let Some((id, _)) = self.lock().entries.iter().find(|(_, e)| e.hash == hash) {
                return Ok(Imported::Duplicate { of: *id });
            }
            // No lock while importing: fetching keychains waits on the network
            let (state, keychains) = self.run(&source, None).await?;
            let mut inner = self.lock();
            let id = FlightId(inner.next_id);
            inner.next_id += 1;
            let imported = Self::imported(id, &state);
            inner.entries.insert(
                id,
                Entry {
                    source,
                    hash,
                    keychains,
                    state,
                },
            );
            Ok(imported)
        })
    }

    fn reimport(&self, which: Reimport) -> BoxFuture<'_, Result<Vec<Imported>, Error>> {
        Box::pin(async move {
            let todo: Vec<(FlightId, Source, Option<Keychains>)> = {
                let inner = self.lock();
                inner
                    .entries
                    .iter()
                    .filter(|(id, entry)| match &which {
                        Reimport::Pending => matches!(entry.state, State::Pending(_)),
                        Reimport::Outdated => match &entry.state {
                            State::Ready(log) => {
                                log.meta.source.importer != flight_import::IMPORTER
                            }
                            State::Pending(_) => false,
                        },
                        Reimport::Ids(ids) => ids.contains(id),
                    })
                    .map(|(id, e)| (*id, e.source.clone(), e.keychains.clone()))
                    .collect()
            };
            let mut results = Vec::with_capacity(todo.len());
            for (id, source, known) in todo {
                let (state, keychains) = self.run(&source, known).await?;
                results.push(Self::imported(id, &state));
                if let Some(entry) = self.lock().entries.get_mut(&id) {
                    entry.state = state;
                    entry.keychains = keychains;
                }
            }
            Ok(results)
        })
    }

    fn list(&self, _query: FlightQuery) -> BoxFuture<'_, Result<Vec<CatalogRow>, Error>> {
        Box::pin(async move {
            Ok(self
                .lock()
                .entries
                .iter()
                .map(|(id, entry)| CatalogRow {
                    id: *id,
                    name: entry.source.name.clone(),
                    summary: match &entry.state {
                        State::Ready(log) => Some(log.summary.clone()),
                        State::Pending(_) => None,
                    },
                    pending: match &entry.state {
                        State::Ready(_) => None,
                        State::Pending(reason) => Some(reason.clone()),
                    },
                })
                .collect())
        })
    }

    fn flight(&self, id: FlightId) -> BoxFuture<'_, Result<Arc<FlightLog>, Error>> {
        Box::pin(async move {
            match self.lock().entries.get(&id).map(|e| &e.state) {
                Some(State::Ready(log)) => Ok(Arc::clone(log)),
                Some(State::Pending(_)) => Err(Error::Pending(id)),
                None => Err(Error::NotFound(id)),
            }
        })
    }
}
