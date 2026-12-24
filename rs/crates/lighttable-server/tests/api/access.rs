//! Who may call which route: every route of the API is in this table.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::common::{As, Server, for_person, person, service, to, token};

/// The answers to nobody, a guest, somebody without a right, a reader, an editor, an admin without a right, a service
/// that does not say for whom it acts, and a service for the reader.
type Expected = [u16; 8];

/// Whoever has signed in.
const SIGNED_IN: Expected = [401, 403, 200, 200, 200, 200, 400, 200];
const READ: Expected = [401, 403, 403, 200, 200, 403, 400, 200];
const EDIT: Expected = [401, 403, 403, 403, 200, 403, 400, 403];
const ADMIN: Expected = [401, 403, 403, 403, 403, 200, 403, 403];

struct Route {
    method: &'static str,
    /// As in the interface description.
    path: &'static str,
    /// What is asked for in the query.
    query: &'static str,
    body: Option<Value>,
    expected: Expected,
}

fn route(method: &'static str, path: &'static str, expected: Expected) -> Route {
    Route {
        method,
        path,
        query: "",
        body: None,
        expected,
    }
}

impl Route {
    fn with(self, body: Value) -> Self {
        Self {
            body: Some(body),
            ..self
        }
    }

    fn asking(self, query: &'static str) -> Self {
        Self { query, ..self }
    }
}

fn table() -> Vec<Route> {
    let one = "/v1/artifacts/{id}";
    vec![
        route("GET", "/v1/sign-in", [200; 8]),
        route("GET", "/v1/me", SIGNED_IN),
        route("GET", "/v1/terms", SIGNED_IN),
        route("GET", "/v1/directory", SIGNED_IN).asking("?q=ada"),
        route("GET", "/v1/artifacts", SIGNED_IN),
        route("POST", "/v1/artifacts", SIGNED_IN).with(json!({"title": "New"})),
        route("GET", one, READ),
        route("PATCH", one, EDIT).with(json!({"title": "Renamed"})),
        route("POST", "/v1/artifacts/{id}/links", READ).with(json!({"direction": "read"})),
        route("POST", "/v1/artifacts/{id}/links", EDIT)
            .with(json!({"direction": "upload", "based_on": 2})),
        // a service looks at nothing: it takes a link
        route(
            "POST",
            "/v1/artifacts/{id}/view",
            [401, 403, 403, 200, 200, 403, 400, 400],
        )
        .with(json!({})),
        route("POST", "/v1/artifacts/{id}/extend", EDIT).with(json!({})),
        route("PUT", "/v1/artifacts/{id}/grants", EDIT)
            .with(json!({"kind": "person", "id": "cleo", "right": "read"})),
        route("DELETE", "/v1/artifacts/{id}/grants", EDIT).asking("?kind=person&id=cleo"),
        // whoever has the address learns whom to ask
        route("GET", "/v1/artifacts/{id}/contacts", SIGNED_IN),
        route("GET", "/v1/artifacts/{id}/versions", EDIT),
        route("POST", "/v1/artifacts/{id}/versions/{number}/restore", EDIT)
            .with(json!({"based_on": 2})),
        route("DELETE", "/v1/artifacts/{id}/versions/{number}", EDIT),
        route("POST", "/v1/reach", SIGNED_IN).with(json!({"artifacts": []})),
        route("GET", "/v1/admin/artifacts", ADMIN),
        route("PUT", "/v1/admin/artifacts/{id}/editor", ADMIN)
            .with(json!({"person_id": "ada", "reason": "Ben left"})),
        route("PUT", "/v1/admin/terms", ADMIN)
            .with(json!({"private_hours": 24, "shared_days": 90, "version_days": 30})),
        route(
            "POST",
            "/v1/crews/{crew_id}/passes",
            [401, 403, 403, 403, 403, 403, 400, 200],
        )
        .with(json!({"crew_name": "Ops", "artifacts": []})),
        route(
            "DELETE",
            "/v1/crews/{crew_id}",
            [401, 403, 403, 403, 403, 403, 200, 200],
        ),
        // last, because they delete
        route("DELETE", one, EDIT),
        route("DELETE", "/v1/admin/artifacts/{id}", ADMIN).asking("?reason=Asked"),
    ]
}

/// An artifact of Ada's that Cleo may read, with an old version.
async fn artifact(server: &Server) -> String {
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    server.fill(&ada, &id, &[("note.txt", "Again")]).await;
    server
        .share(&ada, &id, to("cleo"), "read")
        .await
        .expect(204);
    id
}

#[tokio::test]
async fn every_route_checks_who_asks() {
    let server = Server::new().await;
    let callers: [(&str, As); 8] = [
        ("nobody", token(Some("nobody".to_owned()))),
        ("a guest", person("gus")),
        ("a stranger", person("ben")),
        ("a reader", person("cleo")),
        ("an editor", person("ada")),
        ("an admin", person("root")),
        ("a service for nobody", service()),
        ("a service for a reader", for_person("cleo")),
    ];
    let mut id = artifact(&server).await;
    for Route {
        method,
        path,
        query,
        body,
        expected,
    } in table()
    {
        for ((who, caller), expected) in callers.iter().zip(expected) {
            let path = path
                .replace("{id}", &id)
                .replace("{number}", "1")
                .replace("{crew_id}", "crew");
            let path = format!("{path}{query}");
            let answer = server.send(caller, method, &path, body.clone()).await;
            let (status, content) = (answer.status, answer.json());
            let is_right = match expected {
                200 => status.is_success(),
                expected => status.as_u16() == expected,
            };
            assert!(is_right, "{method} {path} by {who}: {status} {content}");
            if method != "GET" && status.is_success() {
                id = artifact(&server).await;
            }
        }
    }
}

#[test]
fn the_table_is_complete() {
    let described: Value =
        serde_json::from_str(&lighttable_server::openapi_json()).expect("a description");
    let described: BTreeSet<_> = described["paths"]
        .as_object()
        .expect("paths")
        .iter()
        .flat_map(|(path, methods)| {
            let methods = methods.as_object().expect("methods").keys();
            methods.map(move |method| (method.to_uppercase(), path.clone()))
        })
        .collect();
    let tested: BTreeSet<_> = table()
        .into_iter()
        .map(|route| (route.method.to_owned(), route.path.to_owned()))
        .collect();
    assert_eq!(described, tested);
}
