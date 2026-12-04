//! Where flights are kept. The viewer, the CLI and the MCP server only see the [`Backend`] trait:
//! whether the flights are in memory, in a local folder or on a server is the backend's business.
//!
//! Importing goes through the backend: it keeps the source file, fetches what the import needs
//! (the keychains of a DJI log of version 13 or later, through a [`KeychainProvider`]), imports,
//! and keeps the flight. A flight that waits for its keychains is kept as pending, and imported
//! again with [`Backend::reimport`] once a key is set.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use flight_model::{FlightLog, Summary};

pub mod keychains;
mod memory;

#[cfg(feature = "dji-api")]
pub use keychains::DjiApi;
pub use keychains::{KeychainError, KeychainProvider, NoKeychains};
pub use memory::MemoryBackend;

/// A future the backends return: `Send` on native targets, where it may run on another thread;
/// not on the web, where futures run on the page's only thread
#[cfg(not(target_arch = "wasm32"))]
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
#[cfg(target_arch = "wasm32")]
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// `Send + Sync` on native targets, nothing on the web
#[cfg(not(target_arch = "wasm32"))]
pub trait Shared: Send + Sync {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> Shared for T {}
#[cfg(target_arch = "wasm32")]
pub trait Shared {}
#[cfg(target_arch = "wasm32")]
impl<T> Shared for T {}

/// One file is one flight: its id names both
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FlightId(pub u64);

impl fmt::Display for FlightId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A file to import
#[derive(Clone)]
pub struct Source {
    /// File name: it helps to recognize the format
    pub name: String,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Source")
            .field("name", &self.name)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// What an import gave
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Imported {
    Done {
        flight: FlightId,
    },
    /// The same file is already there
    Duplicate {
        of: FlightId,
    },
    /// The source is kept, the flight waits
    Pending {
        flight: FlightId,
        reason: Pending,
    },
}

/// Why a flight waits
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    /// No DJI key is set
    NoKey,
    /// The DJI API couldn't give the keychains: network, wrong key…
    Keychains(String),
}

/// Which flights to import again from their sources
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reimport {
    /// Those waiting for keychains, once a key is set or the network is back
    Pending,
    /// Those imported by an older importer
    Outdated,
    Ids(Vec<FlightId>),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("the format of {0} isn't known")]
    UnknownFormat(String),
    #[error("{name} can't be read: {message}")]
    Parse { name: String, message: String },
    #[error("no flight {0}")]
    NotFound(FlightId),
    #[error("flight {0} waits for its keychains")]
    Pending(FlightId),
}

/// Which flights to list
#[derive(Debug, Clone, Default)]
pub struct FlightQuery {}

/// A row of the catalog
#[derive(Debug, Clone)]
pub struct CatalogRow {
    pub id: FlightId,
    /// File name of the source
    pub name: String,
    /// None while the flight waits
    pub summary: Option<Summary>,
    pub pending: Option<Pending>,
}

pub trait Backend: Shared {
    fn import(&self, source: Source) -> BoxFuture<'_, Result<Imported, Error>>;
    /// Imports again from the stored sources
    fn reimport(&self, which: Reimport) -> BoxFuture<'_, Result<Vec<Imported>, Error>>;
    fn list(&self, query: FlightQuery) -> BoxFuture<'_, Result<Vec<CatalogRow>, Error>>;
    fn flight(&self, id: FlightId) -> BoxFuture<'_, Result<Arc<FlightLog>, Error>>;
}
