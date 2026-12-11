use std::fmt;

/// Errors raised by core domain rules or port contracts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    /// Counter reached `u32::MAX` and cannot be incremented further.
    CounterOverflow,
    /// Underlying repository failed to persist or read domain state.
    Storage(String),
    /// Business validation rule failed (e.g., invalid name, drive root, bounds).
    Validation(String),
    /// Resource quota or limit reached (e.g., max 100 sync tasks).
    LimitExceeded(String),
    /// Conflict with an existing resource (duplicate name, overlapping paths, duplicate NAS).
    Conflict(String),
    /// Target entity does not exist.
    NotFound(String),
    /// Network or remote NAS protocol failure.
    Network(String),
    /// Authentication or session token failure.
    Authentication(String),
    /// Local or remote filesystem failure.
    FileSystem(String),
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CounterOverflow => write!(f, "counter value overflowed"),
            Self::Storage(message) => write!(f, "storage error: {message}"),
            Self::Validation(message) => write!(f, "{message}"),
            Self::LimitExceeded(message) => write!(f, "{message}"),
            Self::Conflict(message) => write!(f, "{message}"),
            Self::NotFound(message) => write!(f, "{message}"),
            Self::Network(message) => write!(f, "{message}"),
            Self::Authentication(message) => write!(f, "{message}"),
            Self::FileSystem(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for DomainError {}
