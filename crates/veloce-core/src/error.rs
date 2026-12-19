use thiserror::Error;

#[derive(Debug, Error)]
pub enum VeloceError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("Invalid filename: {0}")]
    InvalidFilename(String),

    #[error("Task not found: {0}")]
    TaskNotFound(String),

    #[error("Invalid task state: {0}")]
    InvalidState(String),

    #[error("File already exists: {0}")]
    FileExists(String),

    #[error("Integrity check failed: {0}")]
    IntegrityFailed(String),

    #[error("Remote resource changed (ETag/Last-Modified mismatch), restart required")]
    RemoteChanged,

    #[error("Network response error (HTTP {status}): {message}")]
    HttpStatus { status: u16, message: String },

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Task cancelled")]
    Cancelled,

    #[error("Internal error: {0}")]
    Internal(String),
}

pub type VeloceResult<T> = Result<T, VeloceError>;
