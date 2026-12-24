//! What admins do.

use std::sync::Arc;

use lighttable_directory::Sample;
use serde_json::json;

use crate::common::{Server, each, for_person, person, to};

#[tokio::test]
async fn admins_see_and_transfer_but_do_not_read() {
    let server = Server::new().await;
    let (root, ada, ben) = (person("root"), person("ada"), person("ben"));
    let id = server.artifact(&ada, "Report").await;
    server
        .share(&ada, &id, to("cleo"), "read")
        .await
        .expect(204);
    let all = server.get(&root, "/v1/admin/artifacts").await.expect(200);
    let row = &all["data"][0];
    assert_eq!(
        (&row["title"], &row["others"]),
        (&json!("Report"), &json!(1))
    );
    assert_eq!(each(&row["editors"], "id"), ["ada"]);
    server
        .get(&root, &format!("/v1/artifacts/{id}"))
        .await
        .refused(403);

    let alone = "/v1/admin/artifacts?without_person=true";
    assert_eq!(
        server.get(&root, alone).await.expect(200)["data"],
        json!([])
    );
    // Ada's account is gone
    let db = &server.state.db;
    db.set_checked("ada", None).await.expect("noted");
    let left = server.get(&root, alone).await.expect(200);
    assert_eq!(each(&left["data"], "id"), [id.as_str()]);

    let editor = format!("/v1/admin/artifacts/{id}/editor");
    let to_root = Some(json!({"person_id": "root", "reason": "Curious"}));
    let to_ben = |reason: &str| Some(json!({"person_id": "ben", "reason": reason}));
    server
        .send(&root, "PUT", &editor, to_ben(" "))
        .await
        .refused(400);
    server
        .send(&root, "PUT", &editor, to_ben("Ada left"))
        .await
        .expect(204);
    let taken = server.send(&root, "PUT", &editor, to_root).await;
    assert_eq!(taken.refused(409).0, "conflict_error", "Ben is there");
    let to_guest = Some(json!({"person_id": "gus", "reason": "x"}));
    server
        .send(&root, "PUT", &editor, to_guest)
        .await
        .refused(400);
    let seen = server
        .get(&ben, &format!("/v1/artifacts/{id}"))
        .await
        .expect(200);
    assert_eq!(seen["right"], "edit");
    let mut names = each(&seen["grants"], "name");
    names.sort();
    assert_eq!(names, ["Ben", "Cleo"], "Ada's right went with the account");
    assert_eq!(
        server.get(&root, alone).await.expect(200)["data"],
        json!([])
    );
}

#[tokio::test]
async fn terms_count_from_now_on() {
    let server = Server::new().await;
    let (root, ada) = (person("root"), person("ada"));
    let before = server.artifact(&ada, "Before").await;
    let terms = json!({"private_hours": 1, "shared_days": 2, "version_days": 0});
    server
        .send(&root, "PUT", "/v1/admin/terms", Some(terms.clone()))
        .await
        .expect(204);
    assert_eq!(
        server.another().get(&ada, "/v1/terms").await.expect(200),
        terms
    );
    let wrong = json!({"private_hours": 0, "shared_days": 2, "version_days": 0});
    server
        .send(&root, "PUT", "/v1/admin/terms", Some(wrong))
        .await
        .refused(400);
    let after = server.artifact(&ada, "After").await;
    let end = async |id: &str| {
        let path = format!("/v1/artifacts/{id}");
        let artifact = server.get(&ada, &path).await.expect(200);
        artifact["expires_at"].as_str().expect("a time").to_owned()
    };
    assert!(end(&after).await < end(&before).await);
}

#[tokio::test]
async fn an_admin_deletes_with_a_reason() {
    let server = Server::new().await;
    let id = server.artifact(&person("ada"), "Report").await;
    let path = format!("/v1/admin/artifacts/{id}");
    let root = person("root");
    server.send(&root, "DELETE", &path, None).await.refused(400);
    let path = format!("{path}?reason=Personal%20data");
    server.send(&root, "DELETE", &path, None).await.expect(204);
    let gone = server
        .get(&person("ada"), &format!("/v1/artifacts/{id}"))
        .await;
    assert_eq!(gone.refused(410).0, "deleted_error");
    lighttable_server::worker::sweep(&server.state.db, &server.state.store)
        .await
        .expect("swept");
    assert_eq!(server.stored_files(), 0, "the bytes are gone, too");
}

#[tokio::test]
async fn the_worker_notices_who_left() {
    let server = Server::new().await;
    let past = r#"{"people": [{"id": "left", "name": "Left"}], "groups": []}"#;
    let past = Sample::from_json(past).expect("a directory");
    let past = server.another_knowing(Arc::new(past));
    past.artifact(&for_person("left"), "Report").await;
    let alone = "/v1/admin/artifacts?without_person=true";
    let state = &server.state;
    lighttable_server::worker::check_people(&state.db, state.directory.as_ref())
        .await
        .expect("checked");
    let found = server.get(&person("root"), alone).await.expect(200);
    assert_eq!(each(&found["data"], "title"), ["Report"]);
}
