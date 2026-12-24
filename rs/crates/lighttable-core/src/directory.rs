//! The port to the organisation's directory.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The directory cannot be asked at the moment; nothing is known then, and nothing is assumed.
#[derive(Debug, Clone, thiserror::Error)]
#[error("the directory cannot be reached: {0}")]
pub struct DirectoryError(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DirectoryPerson {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub mail: Option<String>,
    /// Guests have an account here but do not belong to the organisation.
    #[serde(default)]
    pub is_guest: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DirectoryGroup {
    pub id: String,
    pub name: String,
}

#[async_trait::async_trait]
pub trait Directory: Send + Sync {
    async fn search_people(&self, text: &str) -> Result<Vec<DirectoryPerson>, DirectoryError>;

    async fn search_groups(&self, text: &str) -> Result<Vec<DirectoryGroup>, DirectoryError>;

    /// The person with this object ID, if there is one.
    async fn person(&self, id: &str) -> Result<Option<DirectoryPerson>, DirectoryError>;

    async fn group(&self, id: &str) -> Result<Option<DirectoryGroup>, DirectoryError>;

    /// Which of the groups the person is in, directly or through another group.
    async fn groups_of(
        &self,
        person_id: &str,
        among: &HashSet<String>,
    ) -> Result<HashSet<String>, DirectoryError>;
}
