use std::fmt;

/// Error for invalid tile data (bad sizes, malformed CSV, mismatched layers, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileMapError(pub String);

impl TileMapError {
    pub(crate) fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl fmt::Display for TileMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tilemap error: {}", self.0)
    }
}

impl std::error::Error for TileMapError {}
