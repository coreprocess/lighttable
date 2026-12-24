//! Signing in for an MCP client, with a stand-in for Microsoft Entra ID.

use std::{path::PathBuf, sync::Arc};

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use lighttable_core::id::random_token;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::{Url, form_urlencoded};

use crate::{
    common::{Answer, As, Server, each, token},
    entra::{APP, CLUSTER_TOKEN, Entra, TENANT},
};

const RETURN: &str = "http://localhost:4000/callback";
const VERIFIER: &str = "a-verifier-that-is-long-enough-for-the-standard";

/// What a test changes in a token.
type Change = fn(&mut Value);

/// The file the cluster puts into the pod.
struct TokenFile(PathBuf);

impl TokenFile {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("lighttable-test-{}", random_token(12)));
        std::fs::write(&path, format!("{CLUSTER_TOKEN}\n")).expect("written");
        Self(path)
    }
}

impl Drop for TokenFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

struct Stage {
    entra: Entra,
    token_file: TokenFile,
    server: Server,
}

impl Stage {
    async fn new() -> Self {
        let entra = Entra::start().await;
        let token_file = TokenFile::new();
        let server = Server::with(&variables(&token_file), Some(&entra.authority)).await;
        Self {
            entra,
            token_file,
            server,
        }
    }

    fn another_pod(&self) -> Server {
        let variables = variables(&self.token_file);
        self.server.another_with(&variables, &self.entra.authority)
    }

    /// Everything up to the code the client gets.
    async fn code(&self, client: &str) -> String {
        let back = self.sign_in(&self.server, client).await;
        param(&back, "code").expect("a code")
    }

    async fn sign_in(&self, server: &Server, client: &str) -> Url {
        let (cookie, attempt) = consent(server, client).await;
        let at_entra = confirm(server, Some(&cookie), &attempt).await;
        let back = self.entra.sign_in(&location(&at_entra));
        location(&visit(server, &back, Some(&cookie)).await)
    }

    async fn tokens(&self, client: &str) -> Value {
        let code = self.code(client).await;
        let (status, tokens) = redeem(&self.server, client, &code).await;
        assert_eq!(status, StatusCode::OK, "{tokens}");
        tokens
    }
}

fn variables(token_file: &TokenFile) -> [(&str, &str); 3] {
    let token_file = token_file.0.to_str().expect("text");
    [
        ("ENTRA_TENANT_ID", TENANT),
        ("ENTRA_CLIENT_ID", APP),
        ("AZURE_FEDERATED_TOKEN_FILE", token_file),
    ]
}

fn param(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find_map(|(key, value)| (key == name).then(|| value.into_owned()))
}

fn location(response: &Response) -> Url {
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let target = response.headers()[header::LOCATION].to_str();
    Url::parse(target.expect("text")).expect("an address")
}

async fn visit(server: &Server, path: &str, cookie: Option<&str>) -> Response {
    let mut request = Request::get(path);
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, format!("other=1; {cookie}"));
    }
    server
        .raw(request.body(Body::empty()).expect("a request"))
        .await
}

async fn submit(
    server: &Server,
    path: &str,
    fields: &[(&str, &str)],
    cookie: Option<&str>,
) -> Response {
    let body: String = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish();
    let mut request =
        Request::post(path).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    server
        .raw(request.body(Body::from(body)).expect("a request"))
        .await
}

async fn register(server: &Server) -> String {
    let registration = json!({
        "client_name": "Claude <Code>", "redirect_uris": [RETURN], "token_endpoint_auth_method": "none",
        "application_type": "native",
    });
    let nobody = token(None);
    let client = server.post(&nobody, "/oauth/mcp/register", registration);
    client.await.json()["client_id"]
        .as_str()
        .expect("an ID")
        .to_owned()
}

fn challenge(verifier: &str) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

/// The address of the sign-in page; `change` replaces parameters, an empty value removes one.
fn authorize(client: &str, change: &[(&str, &str)]) -> String {
    let challenge = challenge(VERIFIER);
    let base = [
        ("client_id", client),
        ("redirect_uri", RETURN),
        ("response_type", "code"),
        ("state", "client-state"),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
        ("resource", "http://localhost:8080/mcp"),
    ];
    let pairs = base.iter().filter_map(|(name, value)| {
        let changed = change.iter().find(|(changed, _)| changed == name);
        let value = changed.map_or(*value, |(_, value)| *value);
        (!value.is_empty()).then_some((*name, value))
    });
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish();
    format!("/oauth/mcp/authorize?{query}")
}

/// Opens the sign-in page; returns the browser's cookie and the form's content.
async fn consent(server: &Server, client: &str) -> (String, String) {
    let response = visit(server, &authorize(client, &[]), None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()[header::SET_COOKIE].to_str();
    let cookie = cookie.expect("text").to_owned();
    assert!(cookie.contains("HttpOnly; SameSite=Lax"), "{cookie}");
    let cookie = cookie.split(';').next().expect("a pair").to_owned();
    let page = to_bytes(response.into_body(), usize::MAX).await;
    let page = String::from_utf8(page.expect("a page").to_vec()).expect("text");
    assert!(page.contains("Claude &lt;Code&gt;") && page.contains("localhost:4000"));
    let (_, rest) = page
        .split_once("name=\"attempt\" value=\"")
        .expect("a form");
    (cookie, rest.split('"').next().expect("a value").to_owned())
}

async fn confirm(server: &Server, cookie: Option<&str>, attempt: &str) -> Response {
    let fields = [("attempt", attempt)];
    submit(server, "/oauth/mcp/authorize", &fields, cookie).await
}

async fn redeem(server: &Server, client: &str, code: &str) -> (StatusCode, Value) {
    redeem_with(server, client, code, VERIFIER, RETURN).await
}

async fn redeem_with(
    server: &Server,
    client: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> (StatusCode, Value) {
    let fields = [
        ("grant_type", "authorization_code"),
        ("client_id", client),
        ("code", code),
        ("code_verifier", verifier),
        ("redirect_uri", redirect_uri),
        ("resource", "http://localhost:8080/mcp"),
    ];
    let answer = Answer::of(submit(server, "/oauth/mcp/token", &fields, None).await).await;
    (answer.status, answer.json())
}

async fn renew(server: &Server, client: &str, tokens: &Value) -> (StatusCode, Value) {
    let fields = [
        ("grant_type", "refresh_token"),
        ("client_id", client),
        (
            "refresh_token",
            tokens["refresh_token"].as_str().expect("a token"),
        ),
    ];
    let answer = Answer::of(submit(server, "/oauth/mcp/token", &fields, None).await).await;
    (answer.status, answer.json())
}

fn access(tokens: &Value) -> As {
    token(Some(
        tokens["access_token"].as_str().expect("a token").to_owned(),
    ))
}

async fn status(server: &Server, who: &As) -> StatusCode {
    server.mcp(who, "tools/list", json!({})).await.status
}

#[tokio::test]
async fn a_client_finds_its_way() {
    let stage = Stage::new().await;
    let server = &stage.server;
    let refused = visit(server, "/mcp", None).await;
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    let challenge = refused.headers()[header::WWW_AUTHENTICATE].to_str();
    let challenge = challenge.expect("text");
    assert_eq!(
        challenge,
        "Bearer scope=\"lighttable\", \
         resource_metadata=\"http://localhost:8080/.well-known/oauth-protected-resource/mcp\""
    );
    let nobody = token(None);
    let resource = "/.well-known/oauth-protected-resource/mcp";
    let resource = server.get(&nobody, resource).await.expect(200);
    assert_eq!(resource["resource"], "http://localhost:8080/mcp");
    let issuer = "http://localhost:8080";
    assert_eq!(resource["authorization_servers"], json!([issuer]));
    let metadata = "/.well-known/oauth-authorization-server";
    let metadata = server.get(&nobody, metadata).await.expect(200);
    assert_eq!(metadata["issuer"], issuer);
    assert_eq!(
        metadata["code_challenge_methods_supported"],
        json!(["S256"])
    );

    let ada = token(Some(stage.entra.token(|_| {})));
    server.artifact(&ada, "Report").await;
    let ben = token(Some(
        stage.entra.token(|claims| claims["oid"] = json!("ben")),
    ));
    server.artifact(&ben, "Ben's").await;

    let client = register(server).await;
    let back = stage.sign_in(server, &client).await;
    assert!(back.as_str().starts_with(RETURN));
    assert_eq!(param(&back, "state").as_deref(), Some("client-state"));
    assert_eq!(param(&back, "iss").as_deref(), Some(issuer));
    let code = param(&back, "code").expect("a code");
    let (_, tokens) = redeem(server, &client, &code).await;
    assert_eq!(tokens["token_type"], "Bearer");
    assert_eq!(tokens["expires_in"], 3600);
    let who = access(&tokens);
    let list = server.tool(&who, "list_artifacts", json!({}));
    assert_eq!(each(&list.await["artifacts"], "title"), ["Report"]);
}

#[tokio::test]
async fn the_api_takes_tokens_of_members_and_of_its_service() {
    let stage = Stage::new().await;
    let me = async |change: Change| {
        let who = token(Some(stage.entra.token(change)));
        stage.server.get(&who, "/v1/me").await
    };
    assert_eq!(me(|_| {}).await.expect(200)["is_admin"], false);
    let admin = me(|claims| claims["roles"] = json!(["Lighttable.Admin"])).await;
    assert_eq!(admin.expect(200)["is_admin"], true);
    let refusals: [(Change, u16); 8] = [
        (|claims| claims["acct"] = json!(1), 403),
        (|claims| claims["acct"] = Value::Null, 403),
        (|claims| claims["scp"] = Value::Null, 401),
        (|claims| claims["aud"] = json!("another app"), 401),
        (|claims| claims["tid"] = json!("another tenant"), 401),
        (|claims| claims["iss"] = json!("https://example.com"), 401),
        (|claims| claims["exp"] = json!(1), 401),
        // not valid yet, but as text
        (|claims| claims["nbf"] = json!("9999999999"), 401),
    ];
    for (number, (change, status)) in refusals.into_iter().enumerate() {
        assert_eq!(me(change).await.status.as_u16(), status, "{number}");
    }
    // the service has a token of its own and says for whom it acts
    let service = stage.entra.token(|claims| {
        claims["scp"] = Value::Null;
        claims["sub"] = claims["oid"].clone();
        claims["roles"] = json!(["Lighttable.Service"]);
    });
    let service = token(Some(service));
    let refused = stage.server.get(&service, "/v1/me").await.refused(400);
    assert!(refused.1.contains("lighttable-acting"), "{}", refused.1);
}

#[tokio::test]
async fn tokens_work_only_where_they_belong() {
    let stage = Stage::new().await;
    let client = register(&stage.server).await;
    let code = stage.code(&client).await;
    let (_, tokens) = redeem(&stage.server, &client, &code).await;
    let refresh = tokens["refresh_token"].as_str().map(str::to_owned);
    let for_the_api = stage.entra.token(|_| {});
    let wrong = [
        ("nothing", None),
        ("an invented token", Some("invented".to_owned())),
        ("a refresh token", refresh),
        ("a code", Some(code)),
        ("a token for the API", Some(for_the_api)),
    ];
    for (what, what_token) in wrong {
        let refused = status(&stage.server, &token(what_token)).await;
        assert_eq!(refused, StatusCode::UNAUTHORIZED, "{what}");
    }
    let refused = visit(&stage.server, "/mcp", None).await;
    assert!(refused.headers().contains_key(header::WWW_AUTHENTICATE));

    let who = access(&tokens);
    assert_eq!(status(&stage.server, &who).await, StatusCode::OK);
    let refused = stage.server.get(&who, "/v1/me").await.status;
    assert_eq!(refused, StatusCode::UNAUTHORIZED, "not for the API");
}

#[tokio::test]
async fn codes_belong_to_one_client_and_work_once() {
    let stage = Stage::new().await;
    let client = register(&stage.server).await;
    let other = register(&stage.server).await;
    let code = stage.code(&client).await;
    let wrong_verifier = "another-verifier-that-is-long-enough-for-the-standard";
    let attempts = [
        (other.as_str(), code.as_str(), VERIFIER, RETURN),
        (&client, &code, wrong_verifier, RETURN),
        (&client, &code, VERIFIER, "http://localhost:4001/callback"),
        (&client, "invented", VERIFIER, RETURN),
    ];
    for (client, code, verifier, redirect_uri) in attempts {
        let (status, body) = redeem_with(&stage.server, client, code, verifier, redirect_uri).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_grant");
    }
    let (status_code, body) = redeem(&stage.server, "invented", &code).await;
    assert_eq!(status_code, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "invalid_client");

    let (_, tokens) = redeem(&stage.server, &client, &code).await;
    let who = access(&tokens);
    assert_eq!(status(&stage.server, &who).await, StatusCode::OK);
    let (_, body) = redeem(&stage.another_pod(), &client, &code).await;
    assert_eq!(body["error"], "invalid_grant", "also on another pod");
    let refused = status(&stage.server, &who).await;
    assert_eq!(refused, StatusCode::UNAUTHORIZED, "the code was stolen");

    let tokens = stage.tokens(&client).await;
    let (_, body) = renew(&stage.server, &other, &tokens).await;
    assert_eq!(body["error"], "invalid_grant", "another client's token");
}

#[tokio::test]
async fn every_renewal_asks_for_the_account_again() {
    let stage = Stage::new().await;
    let client = register(&stage.server).await;
    let first = stage.tokens(&client).await;
    let (renewed, second) = renew(&stage.another_pod(), &client, &first).await;
    assert_eq!(renewed, StatusCode::OK);
    assert_ne!(first["refresh_token"], second["refresh_token"]);
    assert_eq!(
        status(&stage.server, &access(&second)).await,
        StatusCode::OK
    );

    let person = Arc::clone(&stage.entra.person);
    person.lock().expect("no panic").is_down = true;
    let (failed, body) = renew(&stage.server, &client, &second).await;
    assert_eq!(failed, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"], "temporarily_unavailable");
    person.lock().expect("no panic").is_down = false;
    let (renewed, third) = renew(&stage.server, &client, &second).await;
    assert_eq!(renewed, StatusCode::OK, "an outage ends no sign-in");

    person.lock().expect("no panic").is_guest = true;
    let (_, body) = renew(&stage.server, &client, &third).await;
    assert_eq!(body["error"], "invalid_grant");
    let refused = status(&stage.server, &access(&third)).await;
    assert_eq!(refused, StatusCode::UNAUTHORIZED, "at once");

    person.lock().expect("no panic").is_guest = false;
    let again = stage.tokens(&client).await;
    person.lock().expect("no panic").is_blocked = true;
    let (_, body) = renew(&stage.server, &client, &again).await;
    assert_eq!(body["error"], "invalid_grant", "a blocked account");
}

#[tokio::test]
async fn guests_stay_out() {
    let stage = Stage::new().await;
    stage.entra.person.lock().expect("no panic").is_guest = true;
    let client = register(&stage.server).await;
    let back = stage.sign_in(&stage.server, &client).await;
    assert_eq!(param(&back, "error").as_deref(), Some("access_denied"));
    assert!(param(&back, "code").is_none());
    let description = param(&back, "error_description").expect("text");
    assert!(description.contains("guests"), "{description}");
}

#[tokio::test]
async fn a_sign_in_stays_in_its_browser() {
    let stage = Stage::new().await;
    let server = &stage.server;
    let client = register(server).await;
    let (cookie, attempt) = consent(server, &client).await;
    let (other_cookie, other_attempt) = consent(server, &client).await;
    for (cookie, attempt) in [
        (None, attempt.as_str()),
        (Some(other_cookie.as_str()), &attempt),
        (Some(&cookie), &other_attempt),
        (Some(&cookie), &client),
        (Some(&cookie), "invented"),
    ] {
        let response = confirm(server, cookie, attempt).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let at_entra = location(&confirm(server, Some(&cookie), &attempt).await);
    let back = stage.entra.sign_in(&at_entra);
    let unconfirmed = format!("/oauth/mcp/callback?code=entra-code&state={attempt}");
    for (path, cookie) in [
        (back.as_str(), None),
        (&back, Some(other_cookie.as_str())),
        (&unconfirmed, Some(&cookie)),
    ] {
        let response = visit(server, path, cookie).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
    }
    let refused = format!("{}&error=access_denied&error_description=No", back);
    let refused = location(&visit(server, &refused, Some(&cookie)).await);
    assert_eq!(param(&refused, "error").as_deref(), Some("access_denied"));
    let done = visit(server, &back, Some(&cookie)).await;
    let cleared = done.headers()[header::SET_COOKIE].to_str();
    assert!(cleared.expect("text").contains("Max-Age=0"));
    assert!(param(&location(&done), "code").is_some());
}

#[tokio::test]
async fn bad_requests_are_sent_back_only_to_registered_addresses() {
    let stage = Stage::new().await;
    let server = &stage.server;
    let client = register(server).await;
    for foreign in [
        ("client_id", "invented"),
        ("redirect_uri", "https://example.com/callback"),
        ("redirect_uri", "http://localhost:4000/other"),
        ("redirect_uri", ""),
    ] {
        let response = visit(server, &authorize(&client, &[foreign]), None).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{foreign:?}");
    }
    for (change, error) in [
        (("response_type", "token"), "unsupported_response_type"),
        (("code_challenge", ""), "invalid_request"),
        (("code_challenge_method", "plain"), "invalid_request"),
        (("resource", "https://example.com/mcp"), "invalid_target"),
    ] {
        let response = visit(server, &authorize(&client, &[change]), None).await;
        let back = location(&response);
        assert!(back.as_str().starts_with(RETURN));
        assert_eq!(param(&back, "error").as_deref(), Some(error), "{change:?}");
        assert_eq!(param(&back, "state").as_deref(), Some("client-state"));
    }
    let foreign = json!({"redirect_uris": ["https://example.com/callback"]});
    let nobody = token(None);
    let refused = server.post(&nobody, "/oauth/mcp/register", foreign);
    assert_eq!(refused.await.expect(400)["error"], "invalid_redirect_uri");
}

#[tokio::test]
async fn without_the_clusters_token_there_is_no_mcp() {
    let entra = Entra::start().await;
    let variables = [("ENTRA_TENANT_ID", TENANT), ("ENTRA_CLIENT_ID", APP)];
    let server = Server::with(&variables, Some(&entra.authority)).await;
    for path in ["/mcp", "/.well-known/oauth-authorization-server"] {
        let response = visit(&server, path, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}
