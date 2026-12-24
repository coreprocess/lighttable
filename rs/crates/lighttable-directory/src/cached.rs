//! Answers of the directory are reused for a short time: every file of a report asks again who may open it.

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use lighttable_core::directory::{Directory, DirectoryError, DirectoryGroup, DirectoryPerson};

/// Whoever leaves a group is out after this long at most.
const LIFETIME: Duration = Duration::from_secs(5 * 60);
/// More answers than this are never kept.
const CAPACITY: usize = 50_000;

struct Answers<K, V>(Mutex<HashMap<K, (V, Instant)>>);

impl<K: Eq + Hash, V: Clone> Answers<K, V> {
    fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    fn get(&self, key: &K) -> Option<V> {
        let answers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (value, at) = answers.get(key)?;
        (at.elapsed() < LIFETIME).then(|| value.clone())
    }

    fn put(&self, key: K, value: V) {
        let mut answers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if answers.len() >= CAPACITY {
            answers.retain(|_, (_, at)| at.elapsed() < LIFETIME);
        }
        if answers.len() >= CAPACITY {
            answers.clear();
        }
        answers.insert(key, (value, Instant::now()));
    }
}

/// A directory that remembers people and memberships for five minutes. Searches and failures are not kept.
pub struct Cached<D> {
    directory: D,
    people: Answers<String, Option<DirectoryPerson>>,
    /// By person and group.
    members: Answers<(String, String), bool>,
}

impl<D: Directory> Cached<D> {
    pub fn new(directory: D) -> Self {
        Self {
            directory,
            people: Answers::new(),
            members: Answers::new(),
        }
    }
}

#[async_trait]
impl<D: Directory> Directory for Cached<D> {
    async fn search_people(&self, text: &str) -> Result<Vec<DirectoryPerson>, DirectoryError> {
        self.directory.search_people(text).await
    }

    async fn search_groups(&self, text: &str) -> Result<Vec<DirectoryGroup>, DirectoryError> {
        self.directory.search_groups(text).await
    }

    async fn person(&self, id: &str) -> Result<Option<DirectoryPerson>, DirectoryError> {
        let key = id.to_owned();
        if let Some(person) = self.people.get(&key) {
            return Ok(person);
        }
        let person = self.directory.person(id).await?;
        self.people.put(key, person.clone());
        Ok(person)
    }

    async fn group(&self, id: &str) -> Result<Option<DirectoryGroup>, DirectoryError> {
        self.directory.group(id).await
    }

    async fn groups_of(
        &self,
        person_id: &str,
        among: &HashSet<String>,
    ) -> Result<HashSet<String>, DirectoryError> {
        let mut found = HashSet::new();
        let mut unknown = HashSet::new();
        for group in among {
            match self.members.get(&(person_id.to_owned(), group.clone())) {
                Some(true) => {
                    found.insert(group.clone());
                }
                Some(false) => {}
                None => {
                    unknown.insert(group.clone());
                }
            }
        }
        if unknown.is_empty() {
            return Ok(found);
        }
        let asked = self.directory.groups_of(person_id, &unknown).await?;
        for group in unknown {
            let is_member = asked.contains(&group);
            self.members
                .put((person_id.to_owned(), group.clone()), is_member);
            if is_member {
                found.insert(group);
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Everyone is in every group; counts the questions and refuses the first.
    #[derive(Default)]
    struct Asked(AtomicUsize);

    #[async_trait]
    impl Directory for Asked {
        async fn search_people(&self, _: &str) -> Result<Vec<DirectoryPerson>, DirectoryError> {
            Ok(Vec::new())
        }

        async fn search_groups(&self, _: &str) -> Result<Vec<DirectoryGroup>, DirectoryError> {
            Ok(Vec::new())
        }

        async fn person(&self, _: &str) -> Result<Option<DirectoryPerson>, DirectoryError> {
            Ok(None)
        }

        async fn group(&self, _: &str) -> Result<Option<DirectoryGroup>, DirectoryError> {
            Ok(None)
        }

        async fn groups_of(
            &self,
            _: &str,
            among: &HashSet<String>,
        ) -> Result<HashSet<String>, DirectoryError> {
            if self.0.fetch_add(among.len(), Ordering::SeqCst) == 0 {
                return Err(DirectoryError("not yet".to_owned()));
            }
            Ok(among.clone())
        }
    }

    #[tokio::test]
    async fn only_what_is_new_is_asked() {
        let directory = Cached::new(Asked::default());
        let groups = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        let ask = async |names: &[&str]| directory.groups_of("ada", &groups(names)).await;
        assert!(ask(&["a"]).await.is_err(), "a failure is no answer");
        assert_eq!(ask(&["a"]).await.expect("asked"), groups(&["a"]));
        assert_eq!(ask(&["a", "b"]).await.expect("asked"), groups(&["a", "b"]));
        assert_eq!(ask(&["b", "a"]).await.expect("known"), groups(&["a", "b"]));
        assert_eq!(directory.directory.0.load(Ordering::SeqCst), 3);
    }
}
