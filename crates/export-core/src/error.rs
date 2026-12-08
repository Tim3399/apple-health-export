#[derive(Debug, thiserror::Error, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Error))]
pub enum ExportError {
    #[error("storage: {msg}")]
    Storage { msg: String },
    #[error("invalid input: {msg}")]
    Invalid { msg: String },
}

impl From<rusqlite::Error> for ExportError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage { msg: e.to_string() }
    }
}

impl From<serde_json::Error> for ExportError {
    fn from(e: serde_json::Error) -> Self {
        Self::Storage { msg: e.to_string() }
    }
}

pub type Result<T> = std::result::Result<T, ExportError>;
