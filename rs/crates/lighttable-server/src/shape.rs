//! Artifacts as the API shows them.

use lighttable_core::{
    Timestamp,
    access::{Grant, Holder, Members, Pass, Right},
    artifact::{Artifact, Author, File, Version},
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::config::Config;

#[derive(Debug, Serialize, ToSchema)]
pub struct Summary {
    pub id: String,
    pub title: String,
    /// Where people open it, and what agents are given.
    pub address: String,
    pub created_at: Timestamp,
    /// When the title, the files or the recipients changed last.
    pub changed_at: Timestamp,
    pub expires_at: Timestamp,
    pub creator: Author,
    /// Whether it is listed as the asking person's own.
    pub is_own: bool,
    /// Whether people can open it; until then it is private to agents and ends sooner.
    pub is_open_to_people: bool,
    /// Absent until something was uploaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Version>,
    /// What the asking side may do.
    pub right: Right,
    /// Who can open it. Who may only read sees only what reaches themselves.
    pub grants: Vec<Grant>,
    /// Which crews were given it in messages; only for those who may edit.
    pub passes: Vec<Pass>,
}

/// An artifact with its current files.
#[derive(Debug, Serialize, ToSchema)]
pub struct Details {
    #[serde(flatten)]
    pub summary: Summary,
    pub files: Vec<File>,
}

impl Summary {
    /// Nothing when the holder may not open it.
    pub fn of(
        config: &Config,
        artifact: Artifact,
        holder: &Holder,
        members: &Members,
    ) -> Option<Self> {
        let right = artifact.facts.right_of(holder, members)?;
        let is_open_to_people = artifact.facts.is_open_to_people();
        let (grants, passes) = if right == Right::Edit {
            (artifact.facts.grants, artifact.facts.passes)
        } else {
            let theirs = artifact.facts.grants_for(holder, members);
            (theirs.cloned().collect(), Vec::new())
        };
        Some(Self {
            address: config.artifact_address(&artifact.id),
            id: artifact.id,
            title: artifact.title,
            created_at: artifact.created_at,
            changed_at: artifact.changed_at,
            expires_at: artifact.expires_at,
            creator: artifact.creator,
            is_own: matches!(holder, Holder::Person(id) if artifact.owner_id.as_ref() == Some(id)),
            is_open_to_people,
            current: artifact.current,
            right,
            grants,
            passes,
        })
    }
}
