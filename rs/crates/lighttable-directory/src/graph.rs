//! Microsoft Graph. It needs the application permissions `User.ReadBasic.All` and `GroupMember.Read.All`.

use std::{collections::HashSet, sync::Arc, time::Duration};

use async_trait::async_trait;
use futures::future::try_join_all;
use lighttable_core::directory::{Directory, DirectoryError, DirectoryGroup, DirectoryPerson};
use reqwest::{RequestBuilder, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use url::Url;

use crate::tokens::TokenSource;

const GRAPH: &str = "https://graph.microsoft.com";
const TIMEOUT: Duration = Duration::from_secs(15);
const FOUND: &str = "10";
/// Graph checks this many groups at once.
const GROUPS_PER_REQUEST: usize = 20;
const PERSON_FIELDS: &str = "id,displayName,mail,userPrincipalName";
const GROUP_FIELDS: &str = "id,displayName";

pub struct Graph {
    base: Url,
    scope: String,
    tokens: Arc<dyn TokenSource>,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct List<T> {
    value: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    id: String,
    display_name: Option<String>,
    mail: Option<String>,
    user_principal_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Group {
    id: String,
    display_name: Option<String>,
}

impl From<User> for DirectoryPerson {
    fn from(user: User) -> Self {
        let account = user.user_principal_name.unwrap_or_default();
        Self {
            name: user.display_name.unwrap_or_else(|| account.clone()),
            id: user.id,
            // the basic permission does not show what kind of account it is, but the names of guests are made this way
            is_guest: account.contains("#EXT#"),
            mail: user.mail,
        }
    }
}

impl From<Group> for DirectoryGroup {
    fn from(group: Group) -> Self {
        Self {
            name: group.display_name.unwrap_or_else(|| group.id.clone()),
            id: group.id,
        }
    }
}

fn error(cause: impl std::fmt::Display) -> DirectoryError {
    DirectoryError(cause.to_string())
}

/// Object IDs are GUIDs; nothing else gets into an address of Graph.
fn is_object_id(text: &str) -> bool {
    text.len() == 36
        && text
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
}

/// A search expression over the fields; what would end the quoted text is left out.
fn search(fields: &[&str], text: &str) -> String {
    let text = text.replace(['"', '\\'], " ");
    let terms: Vec<String> = fields
        .iter()
        .map(|field| format!("\"{field}:{}\"", text.trim()))
        .collect();
    terms.join(" OR ")
}

impl Graph {
    pub fn new(tokens: Arc<dyn TokenSource>) -> reqwest::Result<Self> {
        let base = Url::parse(GRAPH).expect("an address");
        Self::at(base, tokens)
    }

    fn at(base: Url, tokens: Arc<dyn TokenSource>) -> reqwest::Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            scope: format!("{GRAPH}/.default"),
            base,
            tokens,
            http,
        })
    }

    fn address(&self, path: &str) -> Url {
        self.base.join(path).expect("a path joins any web address")
    }

    /// Nothing when Graph does not have it.
    async fn ask<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
    ) -> Result<Option<T>, DirectoryError> {
        let token = self.tokens.token(&self.scope).await.map_err(error)?;
        let response = request
            // searches need it
            .header("ConsistencyLevel", "eventual")
            .bearer_auth(token)
            .send()
            .await
            .map_err(|cause| error(cause.without_url()))?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(DirectoryError(format!("Microsoft Graph answered {status}")));
        }
        let body = response.json().await;
        body.map(Some).map_err(|cause| error(cause.without_url()))
    }

    async fn find<T: DeserializeOwned>(
        &self,
        path: &str,
        fields: &str,
        search: String,
    ) -> Result<Vec<T>, DirectoryError> {
        let request = self.http.get(self.address(path)).query(&[
            ("$search", search.as_str()),
            ("$select", fields),
            ("$top", FOUND),
        ]);
        let found: Option<List<T>> = self.ask(request).await?;
        Ok(found.map(|list| list.value).unwrap_or_default())
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        id: &str,
        fields: &str,
    ) -> Result<Option<T>, DirectoryError> {
        if !is_object_id(id) {
            return Ok(None);
        }
        let address = self.address(&format!("{path}/{id}"));
        self.ask(self.http.get(address).query(&[("$select", fields)]))
            .await
    }
}

#[async_trait]
impl Directory for Graph {
    async fn search_people(&self, text: &str) -> Result<Vec<DirectoryPerson>, DirectoryError> {
        let search = search(&["displayName", "mail"], text);
        let found: Vec<User> = self.find("/v1.0/users", PERSON_FIELDS, search).await?;
        Ok(found.into_iter().map(Into::into).collect())
    }

    async fn search_groups(&self, text: &str) -> Result<Vec<DirectoryGroup>, DirectoryError> {
        let search = search(&["displayName"], text);
        let found: Vec<Group> = self.find("/v1.0/groups", GROUP_FIELDS, search).await?;
        Ok(found.into_iter().map(Into::into).collect())
    }

    async fn person(&self, id: &str) -> Result<Option<DirectoryPerson>, DirectoryError> {
        let found: Option<User> = self.get("/v1.0/users", id, PERSON_FIELDS).await?;
        Ok(found.map(Into::into))
    }

    async fn group(&self, id: &str) -> Result<Option<DirectoryGroup>, DirectoryError> {
        let found: Option<Group> = self.get("/v1.0/groups", id, GROUP_FIELDS).await?;
        Ok(found.map(Into::into))
    }

    async fn groups_of(
        &self,
        person_id: &str,
        among: &HashSet<String>,
    ) -> Result<HashSet<String>, DirectoryError> {
        if !is_object_id(person_id) {
            return Ok(HashSet::new());
        }
        let address = self.address(&format!("/v1.0/users/{person_id}/checkMemberGroups"));
        let groups: Vec<&String> = among.iter().filter(|id| is_object_id(id)).collect();
        let requests = groups.chunks(GROUPS_PER_REQUEST).map(|groups| {
            let request = self.http.post(address.clone());
            self.ask::<List<String>>(request.json(&json!({"groupIds": groups})))
        });
        let found = try_join_all(requests).await?;
        let found = found.into_iter().flatten().flat_map(|list| list.value);
        // only what was asked for counts
        Ok(found.filter(|id| among.contains(id)).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use axum::{
        Json, Router,
        extract::{Path, Query},
        http::{HeaderMap, StatusCode},
        routing::{get, post},
    };
    use serde_json::Value;

    use super::*;
    use crate::{testing::serve, tokens::TokenError};

    const ADA: &str = "00000000-0000-0000-0000-00000000000a";
    const GUEST: &str = "00000000-0000-0000-0000-00000000000b";

    struct Fixed;

    #[async_trait]
    impl TokenSource for Fixed {
        async fn token(&self, scope: &str) -> Result<String, TokenError> {
            assert_eq!(scope, "https://graph.microsoft.com/.default");
            Ok("token".to_owned())
        }
    }

    fn user(id: &str) -> Value {
        match id {
            ADA => json!({"id": ADA, "displayName": "Ada", "mail": "ada@example.com",
                "userPrincipalName": "ada@example.com"}),
            _ => json!({"id": GUEST, "displayName": "Guest", "mail": null,
                "userPrincipalName": "guest_example.org#EXT#@example.com"}),
        }
    }

    async fn graph() -> Graph {
        let users = get(
            async |headers: HeaderMap, Query(query): Query<HashMap<String, String>>| {
                assert_eq!(headers["authorization"], "Bearer token");
                assert_eq!(headers["consistencylevel"], "eventual");
                assert_eq!(
                    query["$search"], "\"displayName:a d\" OR \"mail:a d\"",
                    "nothing ends the text"
                );
                Json(json!({"value": [user(ADA)]}))
            },
        );
        let one = get(async |Path(id): Path<String>| {
            if [ADA, GUEST].contains(&id.as_str()) {
                Ok(Json(user(&id)))
            } else {
                Err(StatusCode::NOT_FOUND)
            }
        });
        // in every group whose ID ends with 1
        let check = post(async |Json(body): Json<Value>| {
            let groups = body["groupIds"].as_array().expect("a list").clone();
            assert!(groups.len() <= 20);
            let is_member = |id: &Value| id.as_str().is_some_and(|id| id.ends_with('1'));
            Json(json!({"value": groups.into_iter().filter(is_member).collect::<Vec<_>>()}))
        });
        let broken = get(async || StatusCode::TOO_MANY_REQUESTS);
        let router = Router::new()
            .route("/v1.0/users", users)
            .route("/v1.0/users/{id}", one)
            .route("/v1.0/users/{id}/checkMemberGroups", check)
            .route("/v1.0/groups", broken);
        Graph::at(serve(router).await, Arc::new(Fixed)).expect("set up")
    }

    #[tokio::test]
    async fn people_are_found_and_guests_known() {
        let graph = graph().await;
        let found = graph.search_people("a\"d\\").await.expect("found");
        assert_eq!(found[0].mail.as_deref(), Some("ada@example.com"));
        let person = async |id| graph.person(id).await.expect("asked");
        assert!(!person(ADA).await.expect("known").is_guest);
        assert!(person(GUEST).await.expect("known").is_guest);
        assert!(
            person("00000000-0000-0000-0000-000000000000")
                .await
                .is_none()
        );
        assert!(person("../groups").await.is_none(), "no other address");
        assert!(
            graph.search_groups("x").await.is_err(),
            "a failure is no empty list"
        );
    }

    #[tokio::test]
    async fn many_groups_are_checked_in_parts() {
        let graph = graph().await;
        let groups: HashSet<String> = (0..45)
            .map(|number| format!("00000000-0000-0000-0000-0000000000{number:02}"))
            .collect();
        let found = graph.groups_of(ADA, &groups).await.expect("asked");
        assert_eq!(found.len(), 5);
        assert!(found.is_subset(&groups));
        let none = graph.groups_of("not an ID", &groups).await.expect("asked");
        assert!(none.is_empty());
    }
}
