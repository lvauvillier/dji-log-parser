//! Importers of flight logs into the flight model: one per format, each behind a feature.
//!
//! Importers do no network and hold no secret: what a file needs from outside, such as the
//! keychains of a DJI log of version 13 or later, is asked with [`Importer::needs`] and given back
//! in the [`ImportContext`].

use flight_model::FlightLog;

#[cfg(feature = "dji")]
pub mod dji;

/// Name and version of the importers: a flight is imported again when it changes
pub const IMPORTER: &str = concat!("flight-import ", env!("CARGO_PKG_VERSION"));

/// How sure an importer is that a file is its format
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    No,
    Maybe,
    Sure,
}

/// What an import needs from outside the file
#[derive(Debug)]
#[non_exhaustive]
pub enum Needs {
    Nothing,
    /// The keychains of an encrypted DJI log, to fetch from the DJI API with these requests, in
    /// order: the next one is tried when the API rejects the department of the previous one
    #[cfg(feature = "dji")]
    Keychains(Vec<dji::KeychainsRequest>),
}

/// What some formats need to be imported
#[derive(Debug, Clone, Default)]
pub struct ImportContext {
    /// Keychains of an encrypted DJI log
    #[cfg(feature = "dji")]
    pub keychains: Option<dji::Keychains>,
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ImportError {
    #[error("unknown format")]
    UnknownFormat,
    #[error("the keychains of this log are needed to read it")]
    NeedsKeychains,
    #[error("{0}")]
    Parse(String),
}

pub trait Importer: Send + Sync {
    /// Name of the format, as shown to people
    fn format(&self) -> &'static str;
    /// How sure the importer is that the file is its format, from its name and first bytes
    fn sniff(&self, name: &str, head: &[u8]) -> Confidence;
    /// What the import needs from outside the file
    fn needs(&self, bytes: &[u8]) -> Result<Needs, ImportError>;
    fn import(&self, bytes: &[u8], ctx: &ImportContext) -> Result<FlightLog, ImportError>;
}

/// The importers of the enabled features
pub fn importers() -> Vec<&'static dyn Importer> {
    vec![
        #[cfg(feature = "dji")]
        &dji::DjiImporter,
    ]
}

/// The importer most sure to read a file, if any
pub fn importer_for(name: &str, head: &[u8]) -> Option<&'static dyn Importer> {
    importers()
        .into_iter()
        .map(|importer| (importer.sniff(name, head), importer))
        .filter(|(confidence, _)| *confidence > Confidence::No)
        .max_by_key(|(confidence, _)| *confidence)
        .map(|(_, importer)| importer)
}
