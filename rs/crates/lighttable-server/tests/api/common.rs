//! A server with people, groups and files.

use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode, header},
    response::Response,
};
use lighttable_core::{directory::Directory, id::random_token};
use lighttable_db::testing::TestDb;
use lighttable_directory::Sample;
use lighttable_server::{
    AppState, Uploads, app,
    config::{Config, SignIn},
    identity::{ACTING_HEADER, Authenticator},
};
use lighttable_store::Store;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::Semaphore};
use tower::ServiceExt;

/// Ada and Cleo are in Sales. Ben is in no group. Gus is a guest. Root is the admin.
const PEOPLE: &str = r#"{
    "people": [
        {"id": "root", "name": "Root", "is_admin": true},
        {"id": "ada", "name": "Ada", "mail": "ada@example.com"},
        {"id": "ben", "name": "Ben", "mail": "ben@example.com"},
        {"id": "cleo", "name": "Cleo"},
        {"id": "gus", "name": "Gus", "is_guest": true}
    ],
    "groups": [{"id": "sales", "name": "Sales", "members": ["ada", "cleo", "gus"]}]
}"#;

/// The files of one test, gone at its end.
pub struct Files(PathBuf);

impl Files {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("lighttable-files-{}", random_token(12)));
        std::fs::create_dir(&path).expect("a writable directory");
        Self(path)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Server {
    pub state: Arc<AppState>,
    pub test_db: Arc<TestDb>,
    files: Arc<Files>,
    router: Router,
}

/// Who sends a request.
#[derive(Clone)]
pub struct As {
    token: Option<String>,
    acting: Option<Value>,
}

/// A person of the directory.
pub fn person(id: &str) -> As {
    As {
        token: Some(format!("dev:{id}")),
        acting: None,
    }
}

pub fn token(token: Option<String>) -> As {
    As {
        token,
        acting: None,
    }
}

/// The service that runs agents, without saying for whom it acts.
pub fn service() -> As {
    person("service")
}

/// The service, with what it says about whom it acts for.
pub fn acting(acting: Value) -> As {
    As {
        acting: Some(acting),
        ..service()
    }
}

/// The service for a person of the directory.
pub fn for_person(id: &str) -> As {
    let name = format!("{}{}", id[..1].to_uppercase(), &id[1..]);
    acting(json!({"person": {"id": id, "name": name}}))
}

/// The service for a crew that Ada started.
pub fn crew(id: &str) -> As {
    let started_by = json!({"id": "ada", "name": "Ada"});
    acting(json!({"crew": {"id": id, "name": format!("Crew {id}"), "started_by": started_by}}))
}

/// An answer.
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}

impl Answer {
    pub async fn of(response: Response) -> Self {
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.expect("a body");
        Self {
            status: parts.status,
            headers: parts.headers,
            bytes: bytes.to_vec(),
        }
    }

    pub fn json(&self) -> Value {
        if self.bytes.is_empty() {
            return Value::Null;
        }
        let text = || String::from_utf8_lossy(&self.bytes).into_owned();
        serde_json::from_slice(&self.bytes).unwrap_or_else(|_| Value::String(text()))
    }

    pub fn header(&self, name: impl header::AsHeaderName) -> &str {
        let value = self.headers.get(name).expect("the header");
        value.to_str().expect("text")
    }

    /// Fails unless the answer has this status; returns its content.
    #[track_caller]
    pub fn expect(self, status: u16) -> Value {
        let content = self.json();
        assert_eq!(self.status.as_u16(), status, "{content}");
        content
    }

    /// The kind and the text of a refusal.
    #[track_caller]
    pub fn refused(self, status: u16) -> (String, String) {
        let content = self.expect(status);
        let part = |name: &str| content["error"][name].as_str().expect("text").to_owned();
        (part("type"), part("message"))
    }
}

impl Server {
    pub async fn new() -> Self {
        Self::with(&[("SIGN_IN", "open")], None).await
    }

    pub async fn with(variables: &[(&str, &str)], authority: Option<&str>) -> Self {
        let test_db = Arc::new(TestDb::new().await);
        Self::on(test_db, Arc::new(Files::new()), variables, authority)
    }

    /// Another pod of the same installation.
    pub fn another(&self) -> Self {
        let (test_db, files) = (Arc::clone(&self.test_db), Arc::clone(&self.files));
        Self::on(test_db, files, &[("SIGN_IN", "open")], None)
    }

    pub fn another_with(&self, variables: &[(&str, &str)], authority: &str) -> Self {
        let (test_db, files) = (Arc::clone(&self.test_db), Arc::clone(&self.files));
        Self::on(test_db, files, variables, Some(authority))
    }

    fn on(
        test_db: Arc<TestDb>,
        files: Arc<Files>,
        variables: &[(&str, &str)],
        authority: Option<&str>,
    ) -> Self {
        let sample = Sample::from_json(PEOPLE).expect("a directory");
        Self::knowing(test_db, files, variables, authority, Arc::new(sample))
    }

    /// Another pod, which asks this directory about people and groups.
    pub fn another_knowing(&self, directory: Arc<dyn Directory>) -> Self {
        let (test_db, files) = (Arc::clone(&self.test_db), Arc::clone(&self.files));
        Self::knowing(test_db, files, &[("SIGN_IN", "open")], None, directory)
    }

    fn knowing(
        test_db: Arc<TestDb>,
        files: Arc<Files>,
        variables: &[(&str, &str)],
        authority: Option<&str>,
        directory: Arc<dyn Directory>,
    ) -> Self {
        let store = format!("file://{}", files.0.display());
        let base = [
            ("PUBLIC_URL", "http://localhost:8080"),
            ("DATABASE_URL", test_db.url.as_str()),
            ("MASTER_KEY", "in the test database"),
            ("BLOB_STORE", &store),
            ("MAX_FILE_MB", "1"),
            ("MAX_ARTIFACT_MB", "2"),
            ("MAX_FILES", "5"),
        ];
        let config = Config::from_lookup(|name| {
            let mut all = variables.iter().chain(&base);
            let found = all.find(|(known, _)| *known == name);
            found.map(|(_, value)| (*value).to_owned())
        });
        let config = config.expect("a valid configuration");
        let sample = Sample::from_json(PEOPLE).expect("a directory");
        let authenticator = match (&config.sign_in, authority) {
            (SignIn::Entra { .. }, Some(authority)) => {
                Authenticator::with_authority(&config.sign_in, sample.clone(), authority)
            }
            (sign_in, _) => Authenticator::new(sign_in, sample.clone()),
        };
        let store = Store::open(&config.blob_store, |_| None).expect("a store");
        let state = Arc::new(AppState {
            authenticator: authenticator.expect("set up"),
            config,
            db: test_db.db.clone(),
            store,
            directory,
            uploads: Uploads {
                turns: Semaphore::new(4),
                patience: Duration::from_millis(300),
            },
        });
        Self {
            router: app(Arc::clone(&state)),
            state,
            test_db,
            files,
        }
    }

    /// How many objects the store holds.
    pub fn stored_files(&self) -> usize {
        fn count(directory: &std::path::Path) -> usize {
            let entries = std::fs::read_dir(directory).expect("readable");
            let count = entries.map(|entry| {
                let path = entry.expect("readable").path();
                if path.is_dir() { count(&path) } else { 1 }
            });
            count.sum()
        }
        count(&self.files.0)
    }

    /// Serves the router on a port of this machine, as a pod does, and says where.
    pub async fn listen(&self) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        tokio::spawn(axum::serve(listener, self.router.clone()).into_future());
        address
    }

    pub async fn raw(&self, request: Request<Body>) -> Response {
        let answer = self.router.clone().oneshot(request).await;
        answer.expect("the router never fails")
    }

    pub async fn send(&self, who: &As, method: &str, path: &str, body: Option<Value>) -> Answer {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = &who.token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        if let Some(acting) = &who.acting {
            let acting = acting.to_string();
            let acting = utf8_percent_encode(&acting, NON_ALPHANUMERIC).to_string();
            request = request.header(ACTING_HEADER, acting);
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        Answer::of(self.raw(request.expect("a request")).await).await
    }

    pub async fn get(&self, who: &As, path: &str) -> Answer {
        self.send(who, "GET", path, None).await
    }

    pub async fn post(&self, who: &As, path: &str, body: Value) -> Answer {
        self.send(who, "POST", path, Some(body)).await
    }

    /// A program without a sign-in uses an address with these headers.
    pub async fn fetch(&self, url: &str, headers: &[(&str, &str)]) -> Answer {
        let mut request = Request::get(local(url));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::empty()).expect("a request");
        Answer::of(self.raw(request).await).await
    }

    pub async fn put(&self, link: &str, path: &str, content: impl Into<Body>) -> Answer {
        let request = Request::put(format!("{}/files/{path}", local(link)));
        let request = request.body(content.into()).expect("a request");
        Answer::of(self.raw(request).await).await
    }

    pub async fn complete(&self, link: &str, says: Value) -> Answer {
        let path = format!("{}/complete", local(link));
        self.send(&token(None), "POST", &path, Some(says)).await
    }

    /// An artifact without files.
    pub async fn draft(&self, who: &As, title: &str) -> String {
        let body = json!({"title": title});
        let created = self.post(who, "/v1/artifacts", body).await.expect(201);
        text(&created["id"])
    }

    /// To replace the version that is there now.
    pub async fn upload_link(&self, who: &As, id: &str) -> String {
        let artifact = format!("/v1/artifacts/{id}");
        let artifact = self.get(who, &artifact).await.expect(200);
        let path = format!("/v1/artifacts/{id}/links");
        let body = json!({"direction": "upload", "based_on": artifact["current"]["number"]});
        text(&self.post(who, &path, body).await.expect(201)["url"])
    }

    pub async fn read_link(&self, who: &As, id: &str) -> String {
        let path = format!("/v1/artifacts/{id}/links");
        let body = json!({"direction": "read"});
        text(&self.post(who, &path, body).await.expect(201)["url"])
    }

    /// Replaces the files of an artifact.
    pub async fn fill(&self, who: &As, id: &str, files: &[(&str, &str)]) -> Value {
        let link = self.upload_link(who, id).await;
        for (path, content) in files {
            let content = (*content).to_owned();
            self.put(&link, path, content).await.expect(201);
        }
        let done = self.complete(&link, json!({"files": files.len()}));
        done.await.expect(200)
    }

    /// An artifact with one file.
    pub async fn artifact(&self, who: &As, title: &str) -> String {
        let id = self.draft(who, title).await;
        self.fill(who, &id, &[("note.txt", "Hello")]).await;
        id
    }

    pub async fn share(&self, who: &As, id: &str, to: Value, right: &str) -> Answer {
        let mut body = to;
        body["right"] = right.into();
        let path = format!("/v1/artifacts/{id}/grants");
        self.send(who, "PUT", &path, Some(body)).await
    }

    /// A request to the MCP server.
    pub async fn mcp(&self, who: &As, method: &str, params: Value) -> Answer {
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        self.post(who, "/mcp", message).await
    }

    async fn call_tool(&self, who: &As, name: &str, arguments: Value) -> (bool, String) {
        let params = json!({"name": name, "arguments": arguments});
        let answer = self.mcp(who, "tools/call", params).await.expect(200);
        let result = &answer["result"];
        let said = result["content"][0]["text"].as_str();
        let said = said.unwrap_or_else(|| panic!("no text: {answer}"));
        (result["isError"] == true, said.to_owned())
    }

    /// What a tool answers.
    pub async fn tool(&self, who: &As, name: &str, arguments: Value) -> Value {
        let (is_error, said) = self.call_tool(who, name, arguments).await;
        assert!(!is_error, "{said}");
        serde_json::from_str(&said).expect("facts")
    }

    pub async fn refused_tool(&self, who: &As, name: &str, arguments: Value) -> String {
        let (is_error, said) = self.call_tool(who, name, arguments).await;
        assert!(is_error, "{said}");
        said
    }
}

/// The part of an address behind the host.
pub fn local(url: &str) -> &str {
    url.strip_prefix("http://localhost:8080").unwrap_or(url)
}

#[track_caller]
pub fn text(value: &Value) -> String {
    value.as_str().expect("text").to_owned()
}

/// These parts of every entry of a list.
pub fn each(list: &Value, name: &str) -> Vec<String> {
    let entries = list.as_array().expect("a list").iter();
    entries.map(|entry| text(&entry[name])).collect()
}

pub fn to(id: &str) -> Value {
    json!({"kind": "person", "id": id})
}
