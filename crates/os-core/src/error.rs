use thiserror::Error;

/// Every way an operation in SalmOS can fail.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OsError {
    #[error("Lua error: {0}")]
    Lua(String),
    #[error("no window called `{0}`")]
    UnknownWindow(String),
    #[error("no app called `{0}`")]
    UnknownApp(String),
    #[error("not allowed: {0}")]
    Denied(String),
    #[error("invalid data: {0}")]
    Invalid(String),
    #[error("storage error: {0}")]
    Store(String),
    #[error("file error: {0}")]
    File(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("{0}")]
    Web(String),
    #[error("brain error: {0}")]
    Brain(String),
    #[error("screen error: {0}")]
    Screen(String),
}

impl From<serde_json::Error> for OsError {
    fn from(error: serde_json::Error) -> Self {
        OsError::Invalid(error.to_string())
    }
}
