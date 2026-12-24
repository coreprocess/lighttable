//! What an artifact consists of.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    Timestamp,
    access::{Facts, Holder},
};

/// Who did something, by the name they had then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Author {
    #[serde(flatten)]
    pub holder: Holder,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct File {
    pub path: String,
    pub size: u64,
    pub media_type: String,
    /// SHA-256 in hexadecimal digits.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Version {
    pub number: u32,
    pub by: Author,
    pub created_at: Timestamp,
    /// How many files, and their size together.
    pub files: u32,
    pub bytes: u64,
    /// The file that is shown first; absent when the list of files is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_path: Option<String>,
    /// When an old version is deleted; absent for the current one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<Timestamp>,
}

/// An artifact with everything that decides who may do what with it.
#[derive(Debug, Clone)]
pub struct Artifact {
    pub id: String,
    pub title: String,
    pub created_at: Timestamp,
    pub changed_at: Timestamp,
    pub expires_at: Timestamp,
    pub creator: Author,
    /// The person in whose list it is "mine". This gives no right.
    pub owner_id: Option<String>,
    /// Absent until something was uploaded.
    pub current: Option<Version>,
    pub facts: Facts,
}
