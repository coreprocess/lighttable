//! The error type of the domain: what went wrong, in the terms a caller can act on.

use crate::Timestamp;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The thing does not exist (or is not visible to the caller).
    #[error("{0} was not found")]
    NotFound(String),
    /// The request cannot be carried out as given; the text tells the caller why.
    #[error("{0}")]
    Invalid(String),
    /// Someone else changed the thing meanwhile, or its state does not allow the change.
    #[error("{0}")]
    Conflict(String),
    /// The caller knows of the thing, but may not do this.
    #[error("{0}")]
    Forbidden(String),
    /// The artifact was there; nothing brings it back.
    #[error("The artifact {} on {}.", if *.is_expired { "expired" } else { "was deleted" }, .ended_at.date())]
    Ended {
        ended_at: Timestamp,
        is_expired: bool,
    },
    /// More than the limits allow.
    #[error("{0}")]
    TooLarge(String),
    /// Something this needs cannot be reached now; worth another try.
    #[error("{0}")]
    Unavailable(String),
    /// Everything the caller cannot act on.
    #[error("{0}")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    pub fn not_found(what: impl Into<String>) -> Self {
        Self::NotFound(what.into())
    }

    pub fn invalid(why: impl Into<String>) -> Self {
        Self::Invalid(why.into())
    }

    pub fn conflict(why: impl Into<String>) -> Self {
        Self::Conflict(why.into())
    }

    pub fn forbidden(why: impl Into<String>) -> Self {
        Self::Forbidden(why.into())
    }

    pub fn internal(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Internal(cause.into())
    }
}
