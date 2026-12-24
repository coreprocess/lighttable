//! A directory from a JSON file, for development and tests.

use std::collections::HashSet;

use async_trait::async_trait;
use lighttable_core::directory::{Directory, DirectoryError, DirectoryGroup, DirectoryPerson};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct SamplePerson {
    #[serde(flatten)]
    pub person: DirectoryPerson,
    #[serde(default)]
    pub is_admin: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct SampleGroup {
    #[serde(flatten)]
    group: DirectoryGroup,
    members: HashSet<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sample {
    pub people: Vec<SamplePerson>,
    groups: Vec<SampleGroup>,
}

impl Sample {
    /// `{"people": [{"id", "name", "mail"?, "is_guest"?, "is_admin"?}], "groups": [{"id", "name", "members"}]}`
    pub fn from_json(json: &str) -> serde_json::Result<Self> {
        serde_json::from_str(json)
    }

    pub fn find(&self, id: &str) -> Option<&SamplePerson> {
        self.people.iter().find(|entry| entry.person.id == id)
    }
}

fn holds(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.trim().to_lowercase())
}

#[async_trait]
impl Directory for Sample {
    async fn search_people(&self, text: &str) -> Result<Vec<DirectoryPerson>, DirectoryError> {
        let people = self.people.iter().map(|entry| &entry.person);
        let found = people.filter(|person| {
            let mail = person.mail.as_deref().unwrap_or_default();
            holds(&person.name, text) || holds(mail, text)
        });
        Ok(found.cloned().collect())
    }

    async fn search_groups(&self, text: &str) -> Result<Vec<DirectoryGroup>, DirectoryError> {
        let groups = self.groups.iter().map(|entry| &entry.group);
        let found = groups.filter(|group| holds(&group.name, text));
        Ok(found.cloned().collect())
    }

    async fn person(&self, id: &str) -> Result<Option<DirectoryPerson>, DirectoryError> {
        Ok(self.find(id).map(|entry| entry.person.clone()))
    }

    async fn group(&self, id: &str) -> Result<Option<DirectoryGroup>, DirectoryError> {
        let found = self.groups.iter().find(|entry| entry.group.id == id);
        Ok(found.map(|entry| entry.group.clone()))
    }

    async fn groups_of(
        &self,
        person_id: &str,
        among: &HashSet<String>,
    ) -> Result<HashSet<String>, DirectoryError> {
        let theirs = self
            .groups
            .iter()
            .filter(|entry| among.contains(&entry.group.id) && entry.members.contains(person_id));
        Ok(theirs.map(|entry| entry.group.id.clone()).collect())
    }
}
