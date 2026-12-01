use std::fmt;

/// Why a Tiled map could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TiledError {
    /// The text is not valid JSON.
    Json { offset: usize, message: String },
    /// Valid JSON, but not a valid map (missing field, wrong type, bad size).
    Invalid(String),
    /// A valid Tiled feature this reader does not handle.
    Unsupported(String),
}

impl fmt::Display for TiledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TiledError::Json { offset, message } => write!(f, "invalid JSON at byte {offset}: {message}"),
            TiledError::Invalid(m) => write!(f, "invalid Tiled map: {m}"),
            TiledError::Unsupported(m) => write!(f, "unsupported Tiled feature: {m}"),
        }
    }
}

impl std::error::Error for TiledError {}
