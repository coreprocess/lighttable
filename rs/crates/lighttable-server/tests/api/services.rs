//! What the service that runs agents does.

use serde_json::{Value, json};

use crate::common::{Server, crew, for_person, person, service, to};

async fn pass(
    server: &Server,
    sender: &crate::common::As,
    crew: &str,
    id: &str,
    right: &str,
) -> Value {
    let path = format!("/v1/crews/{crew}/passes");
    let body = json!({"crew_name": "Ops", "artifacts": [{"id": id, "right": right}]});
    server.post(sender, &path, body).await.expect(200)["data"][0].clone()
}

#[tokio::test]
async fn an_address_in_a_message_works_like_an_attachment() {
    let server = Server::new().await;
    let (ada, ops) = (person("ada"), crew("ops"));
    let id = server.artifact(&ada, "Report").await;
    server.share(&ada, &id, to("ben"), "read").await.expect(204);
    let path = format!("/v1/artifacts/{id}");
    server.get(&ops, &path).await.refused(403);

    let strange = pass(&server, &for_person("cleo"), "ops", &id, "read").await;
    assert_eq!(strange, json!({"id": id, "outcome": "no_access"}));
    // Ben may only read, so the address for editing gives no more
    let given = pass(&server, &for_person("ben"), "ops", &id, "edit").await;
    assert_eq!(
        (&given["outcome"], &given["right"]),
        (&json!("given"), &json!("read"))
    );
    assert_eq!(given["artifact"]["title"], "Report");
    server.another().get(&ops, &path).await.expect(200);
    server
        .send(&ops, "PATCH", &path, Some(json!({"title": "Mine"})))
        .await
        .refused(403);
    let passes = server.get(&ada, &path).await.expect(200)["passes"].clone();
    assert_eq!(
        (&passes[0]["crew_name"], &passes[0]["from_name"]),
        (&json!("Ops"), &json!("Ben"))
    );

    let given = pass(&server, &for_person("ada"), "ops", &id, "edit").await;
    assert_eq!(given["right"], "edit");
    server
        .send(&ops, "PATCH", &path, Some(json!({"title": "Better"})))
        .await
        .expect(204);

    let unshare = format!("{path}/grants?kind=person&id=ben");
    server
        .send(&ada, "DELETE", &unshare, None)
        .await
        .expect(204);
    server.get(&ops, &path).await.expect(200);
    let unshare = format!("{path}/grants?kind=crew&id=ops");
    server
        .send(&ada, "DELETE", &unshare, None)
        .await
        .expect(204);
    server.get(&ops, &path).await.refused(403);

    for (id, outcome) in [("art_x", "unknown"), ("nonsense", "unknown")] {
        let passed = pass(&server, &for_person("ada"), "ops", id, "read").await;
        assert_eq!(passed["outcome"], outcome, "{id}");
    }
    server.send(&ada, "DELETE", &path, None).await.expect(204);
    let passed = pass(&server, &for_person("ada"), "ops", &id, "read").await;
    assert_eq!(passed["outcome"], "ended");
}

#[tokio::test]
async fn guests_get_nothing_through_a_service() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    // Gus is a member of the group, as guests are of teams
    for to in [
        json!({"kind": "group", "id": "sales"}),
        json!({"kind": "organisation"}),
    ] {
        server.share(&ada, &id, to, "read").await.expect(204);
    }
    let given = pass(&server, &for_person("gus"), "ops", &id, "read").await;
    assert_eq!(given["outcome"], "no_access");
    let audience = json!({"artifacts": [id], "people": ["cleo", "gus"]});
    let reached = server.post(&for_person("ada"), "/v1/reach", audience).await;
    let reached = reached.expect(200);
    assert_eq!(reached["data"][0]["people_without_access"], json!(["gus"]));

    let new = json!({"title": "Mine"});
    let new = server.post(&for_person("gus"), "/v1/artifacts", new).await;
    assert_eq!(new.refused(400).0, "invalid_request_error");

    // nor can they look after what a crew of theirs shares
    let started_by = json!({"id": "gus", "name": "Gus"});
    let theirs = json!({"crew": {"id": "one", "name": "One", "started_by": started_by}});
    let theirs = crate::common::acting(theirs);
    let id = server.artifact(&theirs, "Notes").await;
    let refused = server.share(&theirs, &id, to("ben"), "read").await;
    assert_eq!(refused.refused(400).0, "invalid_request_error");
    server
        .share(&theirs, &id, to("ben"), "edit")
        .await
        .expect(204);
}

#[tokio::test]
async fn what_somebody_gave_ends_with_their_account() {
    let server = Server::new().await;
    let (ada, ops) = (person("ada"), crew("ops"));
    let id = server.artifact(&ada, "Report").await;
    server.share(&ada, &id, to("ben"), "edit").await.expect(204);
    pass(&server, &for_person("ben"), "ops", &id, "read").await;
    let path = format!("/v1/artifacts/{id}");
    server.get(&ops, &path).await.expect(200);
    let gone = server.state.db.set_checked("ben", None).await;
    gone.expect("noted");
    server.get(&ops, &path).await.refused(403);
    // so Ada is the last one who can look after it
    let hers = format!("{path}/grants?kind=person&id=ada");
    server.send(&ada, "DELETE", &hers, None).await.refused(409);
    let ask = server.get(&ada, &format!("{path}/contacts")).await;
    assert_eq!(ask.expect(200)["data"][0]["name"], "Ada");
}

#[tokio::test]
async fn what_a_crew_shares_outlives_it() {
    let server = Server::new().await;
    let ops = crew("ops");
    let private = server.artifact(&ops, "Notes").await;
    let shared = server.artifact(&ops, "Report").await;
    let before = server
        .get(&ops, &format!("/v1/artifacts/{shared}"))
        .await
        .expect(200);
    assert_eq!(before["is_open_to_people"], false);
    server
        .share(&ops, &shared, to("ben"), "read")
        .await
        .expect(204);
    let after = server
        .get(&ops, &format!("/v1/artifacts/{shared}"))
        .await
        .expect(200);
    assert!(
        before["expires_at"].as_str() < after["expires_at"].as_str(),
        "it stays longer now"
    );
    let other = json!({"kind": "crew", "id": "helpers", "name": "Helpers"});
    server.share(&ops, &shared, other, "read").await.expect(204);
    server
        .get(&crew("helpers"), &format!("/v1/artifacts/{shared}"))
        .await
        .expect(200);

    for _ in 0..2 {
        server
            .send(&service(), "DELETE", "/v1/crews/ops", None)
            .await
            .expect(204);
    }
    let ada = person("ada");
    server
        .get(&ada, &format!("/v1/artifacts/{private}"))
        .await
        .refused(410);
    let left = server
        .get(&ada, &format!("/v1/artifacts/{shared}"))
        .await
        .expect(200);
    assert_eq!(left["right"], "edit", "who started the crew looks after it");
}

#[tokio::test]
async fn a_post_reaches_whom_it_should() {
    let server = Server::new().await;
    let ops = crew("ops");
    let id = server.artifact(&ops, "Report").await;
    server.share(&ops, &id, to("ben"), "read").await.expect(204);
    let hidden = server.artifact(&person("root"), "Hidden").await;
    let audience = json!({
        "artifacts": [id, hidden, "x"], "people": ["ada", "ben", "cleo"], "groups": ["sales", "other"],
    });
    let reached = server
        .post(&ops, "/v1/reach", audience.clone())
        .await
        .expect(200);
    let first = &reached["data"][0];
    assert_eq!(
        first["people_without_access"],
        json!(["cleo"]),
        "Ada started the crew"
    );
    assert_eq!(first["groups_without_access"], json!(["sales", "other"]));
    assert_eq!(reached["data"][1]["outcome"], "no_access");
    assert_eq!(reached["data"][1].get("title"), None);
    assert_eq!(reached["data"][2]["outcome"], "unknown");

    let sales = json!({"kind": "group", "id": "sales"});
    server.share(&ops, &id, sales, "read").await.expect(204);
    let reached = server
        .post(&ops, "/v1/reach", audience.clone())
        .await
        .expect(200);
    let first = &reached["data"][0];
    assert_eq!(first["people_without_access"], json!([]));
    assert_eq!(first["groups_without_access"], json!(["other"]));
    server
        .share(&ops, &id, json!({"kind": "organisation"}), "read")
        .await
        .expect(204);
    let reached = server.post(&ops, "/v1/reach", audience).await.expect(200);
    assert_eq!(reached["data"][0]["groups_without_access"], json!([]));
}

#[tokio::test]
async fn readers_do_not_learn_who_else_can_read() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    server.share(&ada, &id, to("ben"), "read").await.expect(204);
    let audience = json!({"artifacts": [id], "people": ["cleo"]});
    for (who, outcome) in [("ben", "no_access"), ("ada", "given")] {
        let who_asks = person(who);
        let reached = server.post(&who_asks, "/v1/reach", audience.clone());
        let reached = reached.await.expect(200);
        assert_eq!(reached["data"][0]["outcome"], outcome, "{who}");
    }
}
