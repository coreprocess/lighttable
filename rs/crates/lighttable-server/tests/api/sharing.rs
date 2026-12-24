//! What people do with artifacts and with each other.

use std::{collections::HashSet, sync::Arc};

use async_trait::async_trait;
use lighttable_core::directory::{Directory, DirectoryError, DirectoryGroup, DirectoryPerson};
use serde_json::{Value, json};

use crate::common::{Server, crew, each, person, to};

#[tokio::test]
async fn people_share_and_stop_sharing() {
    let server = Server::new().await;
    let (ada, ben, cleo) = (person("ada"), person("ben"), person("cleo"));
    let id = server.artifact(&ada, "Report").await;
    let path = format!("/v1/artifacts/{id}");
    let sales = json!({"kind": "group", "id": "sales"});
    server.share(&ada, &id, sales, "read").await.expect(204);
    server.get(&ben, &path).await.refused(403);
    let seen = server.get(&cleo, &path).await.expect(200);
    assert_eq!(seen["right"], "read");
    assert_eq!(
        each(&seen["grants"], "name"),
        ["Sales"],
        "only what reaches Cleo"
    );

    let everyone = json!({"kind": "organisation"});
    let refused = server.share(&ada, &id, everyone.clone(), "edit").await;
    refused.refused(400);
    server.share(&ada, &id, everyone, "read").await.expect(204);
    server.get(&ben, &path).await.expect(200);
    server
        .share(&ada, &id, to("gus"), "read")
        .await
        .refused(400);
    server
        .share(&ada, &id, to("nobody"), "read")
        .await
        .refused(404);
    let unknown = json!({"kind": "crew", "id": "ops", "name": "Ops"});
    server.share(&ada, &id, unknown, "read").await.refused(404);

    server.share(&ada, &id, to("ben"), "edit").await.expect(204);
    let mine = format!("{path}/grants?kind=person&id=ada");
    server.send(&ben, "DELETE", &mine, None).await.expect(204);
    server.get(&ada, &path).await.expect(200);
    let last = format!("{path}/grants?kind=person&id=ben");
    server.send(&ben, "DELETE", &last, None).await.refused(409);
    server
        .share(&ben, &id, to("ben"), "read")
        .await
        .refused(409);
    let ask = server
        .get(&ada, &format!("{path}/contacts"))
        .await
        .expect(200);
    assert_eq!(
        ask["data"],
        json!([{"name": "Ben", "mail": "ben@example.com"}])
    );
}

#[tokio::test]
async fn lists_show_what_somebody_can_open() {
    let server = Server::new().await;
    let (ada, ben, cleo) = (person("ada"), person("ben"), person("cleo"));
    let own = server.artifact(&ben, "Own").await;
    let given = server.artifact(&ada, "Given").await;
    let team = server.artifact(&ada, "Team").await;
    let everyone = server.artifact(&ada, "Everyone").await;
    server.artifact(&ada, "Secret").await;
    server
        .share(&ada, &given, to("ben"), "read")
        .await
        .expect(204);
    let sales = json!({"kind": "group", "id": "sales"});
    server.share(&ada, &team, sales, "read").await.expect(204);
    let organisation = json!({"kind": "organisation"});
    server
        .share(&ada, &everyone, organisation, "read")
        .await
        .expect(204);
    for (who, view, expected) in [
        (&ben, "", vec![&everyone, &given, &own]),
        (&ben, "?view=mine", vec![&own]),
        (&ben, "?view=shared", vec![&everyone, &given]),
        (&ben, "?q=eve", vec![&everyone]),
        (&cleo, "?view=shared", vec![&everyone, &team]),
        (&ben, "?limit=1", vec![&everyone]),
    ] {
        let list = server
            .get(who, &format!("/v1/artifacts{view}"))
            .await
            .expect(200);
        let ids = each(&list["data"], "id");
        assert_eq!(ids.iter().collect::<Vec<_>>(), expected, "{view}");
    }
    let first = server.get(&ben, "/v1/artifacts?limit=1").await.expect(200);
    let next = first["next"].as_str().expect("there is more");
    // the last one of the first page goes, and the next page is still the next
    let gone = format!("/v1/artifacts/{everyone}");
    server.send(&ada, "DELETE", &gone, None).await.expect(204);
    let next = format!("/v1/artifacts?after={next}");
    let next = server.get(&ben, &next).await.expect(200);
    assert_eq!(each(&next["data"], "id"), [given, own]);
    assert_eq!(next.get("next"), None);
    server
        .get(&ben, "/v1/artifacts?after=art_x")
        .await
        .refused(400);
    server
        .get(&ben, "/v1/artifacts?view=foreign")
        .await
        .refused(400);
}

#[tokio::test]
async fn an_owner_finds_what_their_group_may_open() {
    let server = Server::new().await;
    let (ada, cleo) = (person("ada"), person("cleo"));
    let id = server.artifact(&ada, "Report").await;
    let sales = json!({"kind": "group", "id": "sales"});
    server.share(&ada, &id, sales, "edit").await.expect(204);
    server
        .share(&ada, &id, to("cleo"), "edit")
        .await
        .expect(204);
    let hers = format!("/v1/artifacts/{id}/grants?kind=person&id=ada");
    server.send(&cleo, "DELETE", &hers, None).await.expect(204);
    let mine = server.get(&ada, "/v1/artifacts?view=mine").await;
    assert_eq!(each(&mine.expect(200)["data"], "id"), [id]);
}

/// A directory that does not answer.
struct Away;

#[async_trait]
impl Directory for Away {
    async fn search_people(&self, _: &str) -> Result<Vec<DirectoryPerson>, DirectoryError> {
        Err(DirectoryError("away".to_owned()))
    }

    async fn search_groups(&self, _: &str) -> Result<Vec<DirectoryGroup>, DirectoryError> {
        Err(DirectoryError("away".to_owned()))
    }

    async fn person(&self, _: &str) -> Result<Option<DirectoryPerson>, DirectoryError> {
        Err(DirectoryError("away".to_owned()))
    }

    async fn group(&self, _: &str) -> Result<Option<DirectoryGroup>, DirectoryError> {
        Err(DirectoryError("away".to_owned()))
    }

    async fn groups_of(
        &self,
        _: &str,
        _: &HashSet<String>,
    ) -> Result<HashSet<String>, DirectoryError> {
        Err(DirectoryError("away".to_owned()))
    }
}

#[tokio::test]
async fn without_the_directory_names_still_count() {
    let server = Server::new().await;
    let (ada, cleo) = (person("ada"), person("cleo"));
    let sales = || json!({"kind": "group", "id": "sales"});
    let named = server.artifact(&ada, "Named").await;
    server
        .share(&ada, &named, to("cleo"), "read")
        .await
        .expect(204);
    server
        .share(&ada, &named, sales(), "read")
        .await
        .expect(204);
    let everyone = server.artifact(&ada, "Everyone").await;
    let organisation = json!({"kind": "organisation"});
    server
        .share(&ada, &everyone, organisation, "read")
        .await
        .expect(204);
    let grouped = server.artifact(&ada, "Grouped").await;
    server
        .share(&ada, &grouped, sales(), "read")
        .await
        .expect(204);

    let away = server.another_knowing(Arc::new(Away));
    let list = away.get(&cleo, "/v1/artifacts?view=shared").await;
    let list = list.expect(200);
    assert_eq!(each(&list["data"], "id"), [everyone, named.clone()]);
    assert_eq!(list["is_incomplete"], true);
    let one = format!("/v1/artifacts/{named}");
    away.get(&cleo, &one).await.expect(200);
    let grouped = format!("/v1/artifacts/{grouped}");
    away.get(&cleo, &grouped).await.refused(503);
}

#[tokio::test]
async fn versions_come_back() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    server.fill(&ada, &id, &[("note.txt", "Second")]).await;
    let path = format!("/v1/artifacts/{id}/versions");
    let restored = format!("{path}/1/restore");
    let stale = json!({"based_on": 1});
    server.post(&ada, &restored, stale).await.refused(409);
    let restored = server.post(&ada, &restored, json!({"based_on": 2})).await;
    let restored = restored.expect(200);
    assert_eq!(restored["version"], 3);
    let link = server.read_link(&ada, &id).await;
    let now = server.fetch(&format!("{link}/files/note.txt"), &[]).await;
    assert_eq!(now.bytes, b"Hello");
    server
        .send(&ada, "DELETE", &format!("{path}/2"), None)
        .await
        .expect(204);
    server
        .send(&ada, "DELETE", &format!("{path}/3"), None)
        .await
        .refused(409);
    let left = server.get(&ada, &path).await.expect(200);
    let numbers = left["data"].as_array().expect("a list").iter();
    let numbers: Vec<_> = numbers.map(|version| version["number"].clone()).collect();
    assert_eq!(numbers, [3, 1]);
}

#[tokio::test]
async fn an_end_is_told() {
    let server = Server::new().await;
    let (ada, ben) = (person("ada"), person("ben"));
    let id = server.artifact(&ada, "Report").await;
    let path = format!("/v1/artifacts/{id}");
    let extend = format!("{path}/extend");
    server
        .post(&ada, &extend, json!({"hours": 0}))
        .await
        .refused(400);
    let day = server
        .post(&ada, &extend, json!({"hours": 24}))
        .await
        .expect(200);
    let longest = server.post(&ada, &extend, json!({})).await.expect(200);
    assert!(day["expires_at"].as_str() < longest["expires_at"].as_str());
    server.send(&ada, "DELETE", &path, None).await.expect(204);
    let gone = server.get(&ben, &path).await.expect(410);
    assert_eq!(gone["error"]["type"], "deleted_error");
    assert!(gone["error"]["ended_at"].is_string());
    for unknown in ["art_unknown", "x", "%FF"] {
        let path = format!("/v1/artifacts/{unknown}");
        server.get(&ada, &path).await.refused(404);
    }
}

#[tokio::test]
async fn a_repeated_request_creates_one_artifact() {
    let server = Server::new().await;
    let ops = crew("ops");
    let body = json!({"title": "Report", "key": "call-1"});
    let first = server
        .post(&ops, "/v1/artifacts", body.clone())
        .await
        .expect(201);
    let again = server
        .another()
        .post(&ops, "/v1/artifacts", body.clone())
        .await;
    assert_eq!(first["id"], again.expect(201)["id"]);
    let other = server
        .post(&crew("other"), "/v1/artifacts", body)
        .await
        .expect(201);
    assert_ne!(first["id"], other["id"]);
}

#[tokio::test]
async fn people_are_found() {
    let server = Server::new().await;
    let ada = person("ada");
    let found = server
        .get(&ada, "/v1/directory?q=EXAMPLE.com")
        .await
        .expect(200);
    assert_eq!(each(&found["people"], "id"), ["ada", "ben"]);
    let found = server.get(&ada, "/v1/directory?q=sal").await.expect(200);
    assert_eq!(each(&found["groups"], "id"), ["sales"]);
    let guest = server.get(&ada, "/v1/directory?q=gus").await.expect(200);
    assert_eq!(guest["people"], json!([]));
    server.get(&ada, "/v1/directory?q=a").await.refused(400);
    let sign_in = server.get(&ada, "/v1/sign-in").await.expect(200);
    assert_eq!(sign_in["sign_in"]["type"], "open");
    let me = server.get(&ada, "/v1/me").await.expect(200);
    assert_eq!(
        (&me["id"], &me["is_admin"]),
        (&json!("ada"), &Value::Bool(false))
    );
}
