//! The MCP server for local agents.

use serde_json::{Value, json};

use crate::common::{Server, each, person, service, text, to, token};

#[tokio::test]
async fn a_local_agent_works_for_its_person() {
    let server = Server::new().await;
    let (ada, ben) = (person("ada"), person("ben"));
    let input = json!({"title": "Report", "keep_days": 7});
    let upload = server.tool(&ada, "upload_artifact", input).await;
    let link = text(&upload["upload_link"]);
    server
        .put(&link, "index.html", "<p>Hello")
        .await
        .expect(201);
    server
        .complete(&link, json!({"files": 1}))
        .await
        .expect(200);
    let address = text(&upload["address"]);
    let shown = server
        .tool(&ada, "get_artifact", json!({"artifact": address}))
        .await;
    assert_eq!(each(&shown["file_list"], "path"), ["index.html"]);
    let refused = server
        .refused_tool(&ben, "get_artifact", json!({"artifact": address}))
        .await;
    assert!(refused.contains("no access"), "{refused}");

    let found = server
        .tool(&ada, "find_recipients", json!({"search": "ben"}))
        .await;
    assert_eq!(each(&found["people"], "id"), ["ben"]);
    let share =
        |right: &str| json!({"artifact": address, "with": "person", "id": "ben", "right": right});
    let shared = server.tool(&ada, "share_artifact", share("read")).await;
    assert_eq!(each(&shared["shared_with"], "name"), ["Ada", "Ben"]);
    let list = server
        .tool(&ben, "list_artifacts", json!({"view": "shared"}))
        .await;
    assert_eq!(each(&list["artifacts"], "title"), ["Report"]);
    let edit = format!("{address}/edit");
    let read = server
        .tool(&ben, "download_artifact", json!({"artifact": edit}))
        .await;
    let file = format!("{}/files/index.html", text(&read["read_link"]));
    assert_eq!(server.fetch(&file, &[]).await.bytes, b"<p>Hello");
    let refused = server
        .refused_tool(&ben, "upload_artifact", json!({"artifact": address}))
        .await;
    assert!(refused.contains("only read"), "{refused}");
    server.tool(&ada, "share_artifact", share("none")).await;
    let list = server.tool(&ben, "list_artifacts", json!({})).await;
    assert_eq!(list["artifacts"], json!([]));

    server
        .tool(
            &ada,
            "extend_artifact",
            json!({"artifact": address, "days": 30}),
        )
        .await;
    let replace = json!({"artifact": address, "based_on": 1, "keep_files": true});
    let replace = server.tool(&ada, "upload_artifact", replace).await;
    assert_eq!(replace["replaces_version"], 1);
    server
        .tool(&ada, "delete_artifact", json!({"artifact": address}))
        .await;
    let gone = server
        .refused_tool(&ada, "get_artifact", json!({"artifact": address}))
        .await;
    assert!(gone.contains("deleted"), "{gone}");
}

#[tokio::test]
async fn an_admins_agent_is_no_admin() {
    let server = Server::new().await;
    let id = server.artifact(&person("ada"), "Report").await;
    let root = person("root");
    for tool in ["get_artifact", "download_artifact", "delete_artifact"] {
        let refused = server
            .refused_tool(&root, tool, json!({"artifact": id}))
            .await;
        assert!(refused.contains("no access"), "{tool}: {refused}");
    }
    // the service has the API
    let refused = server.mcp(&service(), "tools/list", json!({})).await;
    assert_eq!(refused.status, 401);
}

#[tokio::test]
async fn tools_say_what_is_wrong() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    server.share(&ada, &id, to("ben"), "edit").await.expect(204);
    for (tool, input, hint) in [
        ("upload_artifact", json!({}), "title"),
        (
            "upload_artifact",
            json!({"title": "x", "artifact": id}),
            "either",
        ),
        (
            "upload_artifact",
            json!({"artifact": id, "based_on": 7}),
            "1",
        ),
        (
            "share_artifact",
            json!({"artifact": id, "with": "crew", "id": "x", "right": "read"}),
            "person",
        ),
        (
            "share_artifact",
            json!({"artifact": id, "with": "organisation", "right": "edit"}),
            "read",
        ),
        (
            "share_artifact",
            json!({"artifact": id, "with": "person", "id": "ben", "right": "own"}),
            "edit",
        ),
        ("list_artifacts", json!({"view": "foreign"}), "mine"),
        (
            "get_artifact",
            json!({"artifact": "https://example.com/a/1"}),
            "not found",
        ),
        ("get_artifact", json!({"id": id}), "unknown field"),
    ] {
        let refused = server.refused_tool(&ada, tool, input.clone()).await;
        assert!(refused.contains(hint), "{tool} {input}: {refused}");
    }
}

#[tokio::test]
async fn clients_see_the_tools() {
    let server = Server::new().await;
    let tools = server
        .mcp(&person("ada"), "tools/list", json!({}))
        .await
        .expect(200);
    let tools = tools["result"]["tools"].as_array().expect("a list").clone();
    assert_eq!(tools.len(), 8);
    for tool in &tools {
        assert_eq!(
            tool["inputSchema"]["additionalProperties"], false,
            "{}",
            tool["name"]
        );
        assert!(tool["annotations"]["readOnlyHint"].is_boolean());
    }
    let who = person("ada");
    let unknown = server
        .mcp(
            &who,
            "tools/call",
            json!({"name": "other", "arguments": {}}),
        )
        .await;
    assert!(unknown.json()["error"].is_object());
    let nobody = server
        .mcp(&token(Some("x".to_owned())), "tools/list", json!({}))
        .await;
    assert_eq!(nobody.status, 401);
    let _: Value = nobody.json();
}
