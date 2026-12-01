use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("Invalid Api Key")]
    ApiKeyError,

    #[error("DJI Api error: {0}")]
    ApiError(String),

    #[error("Keychain is required")]
    KeychainRequired,

    #[error("Invalid keychain: {0}")]
    InvalidKeychain(String),

    #[error("Missing Auxilliary data: {0}")]
    MissingAuxilliaryData(String),

    #[error("Parse error: {0}")]
    Parse(#[from] binrw::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Base64 decode error: {0}")]
    Base64Decode(#[from] base64::DecodeError),

    #[error("Request request status error: {0}")]
    NetworkRequestStatus(u16),

    #[error("Network connection error")]
    NetworkConnection,
}

impl Error {
    /// Whether the DJI API rejected the department of a keychains request: the department of the
    /// log doesn't match the app that wrote it, another department can be tried (see
    /// [`DJILog::keychains_requests`](crate::DJILog::keychains_requests)).
    pub fn is_department_rejected(&self) -> bool {
        matches!(self, Error::ApiError(message) if message == "invalid ciphertext")
    }
}
