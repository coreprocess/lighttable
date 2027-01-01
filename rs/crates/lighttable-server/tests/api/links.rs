//! Links for programs, as `spec/links.md` describes them.

use axum::body::Body;
use bytes::Bytes;
use futures::stream;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use crate::common::{Server, crew, each, local, person, text, to, token};

const HELLO_SHA256: &str = "185f8db32271fe25f561a6fc938b2e264306ec304eda518007d1764826381969";

#[tokio::test]
async fn a_program_uploads_and_reads() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.draft(&ada, "Report").await;
    let link = server.upload_link(&ada, &id).await;
    let index = server.put(&link, "index.html", "<p>One</p>").await;
    assert_eq!(index.expect(201)["media_type"], "text/html");
    server
        .put(&link, "index.html", "<p>Two</p>")
        .await
        .expect(201);
    let note = server.put(&link, "data/%C3%9Cber%20uns.txt", "Hello").await;
    let file = json!({
        "path": "data/Über uns.txt", "size": 5, "media_type": "text/plain", "sha256": HELLO_SHA256,
    });
    assert_eq!(note.expect(201), file);
    server.put(&link, "gone.txt", "x").await.expect(201);
    for _ in 0..2 {
        let gone = format!("{}/files/gone.txt", local(&link));
        server
            .send(&token(None), "DELETE", &gone, None)
            .await
            .expect(204);
    }
    let manifest = format!("{link}/manifest.json");
    let so_far = server.fetch(&manifest, &[]).await.expect(200);
    assert_eq!(
        each(&so_far["files"], "path"),
        ["data/Über uns.txt", "index.html"]
    );
    assert_eq!(so_far["limits"]["file_bytes"], 1_000_000);
    assert_eq!(so_far["keep_files"], false);
    let nothing = server
        .get(&ada, &format!("/v1/artifacts/{id}"))
        .await
        .expect(200);
    assert_eq!(
        nothing["current"],
        Value::Null,
        "nobody sees it before it is complete"
    );

    let wrong = server.complete(&link, json!({"files": 3})).await;
    assert_eq!(wrong.refused(409).0, "conflict_error");
    let other = json!({"files": 2, "digest": "0".repeat(64)});
    server.complete(&link, other).await.refused(409);
    let says = json!({"files": 2, "bytes": 15, "digest": so_far["digest"]});
    // another pod answers the repetition
    let done = server.complete(&link, says.clone()).await.expect(200);
    let again = server.another().complete(&link, says).await.expect(200);
    assert_eq!(done, again);
    let address = format!("http://localhost:8080/a/{id}");
    let expected = json!({
        "id": id, "title": "Report", "version": 1, "address": address, "files": 2, "bytes": 15,
    });
    assert_eq!(done, expected);
    server.put(&link, "late.txt", "x").await.refused(409);
    let still = server.fetch(&manifest, &[]).await.expect(200);
    assert_eq!(
        still["files"][0], file,
        "a program that was interrupted sees what is there"
    );

    let link = server.read_link(&ada, &id).await;
    let manifest = format!("{link}/manifest.json");
    let manifest = server.fetch(&manifest, &[]).await.expect(200);
    assert_eq!(
        (&manifest["title"], &manifest["version"]),
        (&json!("Report"), &json!(1))
    );
    assert_eq!(manifest["start_path"], "index.html");
    assert!(manifest.get("limits").is_none() && manifest.get("digest").is_none());
    let file = format!("{link}/files/data/%C3%9Cber%20uns.txt");
    let whole = server.fetch(&file, &[]).await;
    assert_eq!(whole.bytes, b"Hello");
    assert_eq!(whole.header("etag"), format!("\"{HELLO_SHA256}\""));
    assert!(
        whole
            .header("content-disposition")
            .starts_with("attachment")
    );
    let part = server.fetch(&file, &[("range", "bytes=1-3")]).await;
    assert_eq!(
        (part.status.as_u16(), part.bytes.as_slice()),
        (206, &b"ell"[..])
    );
    assert_eq!(part.header("content-range"), "bytes 1-3/5");
    let none = server.fetch(&file, &[("range", "bytes=5-")]).await;
    assert_eq!(none.header("content-range"), "bytes */5");
    assert_eq!(none.refused(416).0, "invalid_request_error");
    let known = format!("\"{HELLO_SHA256}\"");
    let known = server.fetch(&file, &[("if-none-match", &known)]).await;
    assert_eq!(known.status, 304);
    let missing = server.fetch(&format!("{link}/files/other"), &[]).await;
    assert_eq!(missing.refused(404).0, "not_found_error");
}

#[tokio::test]
async fn a_link_does_one_thing() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    let read = server.read_link(&ada, &id).await;
    server.put(&read, "x.txt", "x").await.refused(400);
    server.complete(&read, json!({})).await.refused(400);
    let upload = server.upload_link(&ada, &id).await;
    server.put(&upload, "x.txt", "x").await.expect(201);
    let own = server.fetch(&format!("{upload}/files/x.txt"), &[]).await;
    own.refused(400);
    for unknown in ["/l/invented", "/l/invented/manifest.json", "/l/"] {
        server.fetch(unknown, &[]).await.refused(404);
    }
    let manifest = format!("{}/manifest.json", local(&read));
    let nobody = token(None);
    let refused = server.post(&nobody, &manifest, json!({})).await;
    assert_eq!(refused.refused(405).0, "invalid_request_error");
    let long = json!({"files": "x".repeat(20_000)});
    server.complete(&upload, long).await.refused(400);
    // the token is no sign-in, and a sign-in no token
    let secret = read.rsplit('/').next().expect("a token").to_owned();
    server
        .get(&token(Some(secret)), "/v1/me")
        .await
        .refused(401);
}

#[tokio::test]
async fn a_link_ends_with_the_right_of_its_issuer() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    server.share(&ada, &id, to("ben"), "edit").await.expect(204);
    let ben = person("ben");
    let read = server.read_link(&ben, &id).await;
    let upload = server.upload_link(&ben, &id).await;
    server.put(&upload, "x.txt", "x").await.expect(201);
    server.share(&ada, &id, to("ben"), "read").await.expect(204);
    server
        .fetch(&format!("{read}/manifest.json"), &[])
        .await
        .expect(200);
    server.put(&upload, "y.txt", "y").await.refused(403);
    server.complete(&upload, json!({})).await.refused(403);
    let path = format!("/v1/artifacts/{id}/grants?kind=person&id=ben");
    server.send(&ada, "DELETE", &path, None).await.expect(204);
    let refused = server.fetch(&format!("{read}/files/note.txt"), &[]).await;
    assert_eq!(refused.refused(403).0, "permission_error");
    server.share(&ada, &id, to("ben"), "read").await.expect(204);
    let artifact = format!("/v1/artifacts/{id}");
    server
        .send(&ada, "DELETE", &artifact, None)
        .await
        .expect(204);
    server
        .fetch(&format!("{read}/manifest.json"), &[])
        .await
        .refused(404);
}

/// Sends a `PUT` as a proxy does, the whole body before it reads, and returns what came back.
async fn put_over_tcp(server: &Server, path: &str, head: &str, body: &[u8]) -> String {
    let mut connection = TcpStream::connect(server.listen().await)
        .await
        .expect("the server listens");
    let head = format!("PUT {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{head}\r\n");
    connection
        .write_all(head.as_bytes())
        .await
        .expect("the server takes the head");
    connection
        .write_all(body)
        .await
        .expect("the server takes the whole body");
    let mut answer = String::new();
    connection
        .read_to_string(&mut answer)
        .await
        .expect("the server answers");
    answer
}

#[tokio::test]
async fn a_refused_file_is_read_to_its_end() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.draft(&ada, "Large").await;
    let link = server.upload_link(&ada, &id).await;
    let file = format!("{}/files/a", local(&link));
    // more than a connection buffers: a proxy that is still sending when the connection closes never gets the answer
    let large = vec![0; 16_000_000];
    let announced = format!("Content-Length: {}\r\n", large.len());
    let unknown = put_over_tcp(&server, "/l/unknown/files/a", &announced, &large).await;
    assert!(unknown.starts_with("HTTP/1.1 404"), "{unknown}");
    let too_large = put_over_tcp(&server, &file, &announced, &large).await;
    assert!(too_large.starts_with("HTTP/1.1 413"), "{too_large}");
    let nameless = format!("{}/files/", local(&link));
    let nameless = put_over_tcp(&server, &nameless, &announced, &large).await;
    assert!(nameless.starts_with("HTTP/1.1 400"), "{nameless}");
    // the same without saying the size first
    let mut pieces = format!("{:x}\r\n", large.len()).into_bytes();
    pieces.extend_from_slice(&large);
    pieces.extend_from_slice(b"\r\n0\r\n\r\n");
    let in_pieces = "Transfer-Encoding: chunked\r\n";
    let too_large = put_over_tcp(&server, &file, in_pieces, &pieces).await;
    assert!(too_large.starts_with("HTTP/1.1 413"), "{too_large}");
    // whoever asks first is told before it sends anything
    let asking = format!("{announced}Expect: 100-continue\r\n");
    let asked = put_over_tcp(&server, "/l/unknown/files/a", &asking, &[]).await;
    assert!(asked.starts_with("HTTP/1.1 404"), "{asked}");
}

#[tokio::test]
async fn limits_hold() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.draft(&ada, "Large").await;
    let link = server.upload_link(&ada, &id).await;
    let megabyte = Bytes::from(vec![0; 1_000_000]);
    let too_much = Bytes::from(vec![0; 1_000_001]);
    let refused = server.put(&link, "a", too_much.clone()).await.refused(413);
    assert!(refused.1.contains("1 MB"), "{}", refused.1);
    // the same without saying the size first
    let pieces = stream::iter([Ok::<_, std::io::Error>(too_much)]);
    server
        .put(&link, "a", Body::from_stream(pieces))
        .await
        .refused(413);
    server.put(&link, "a", megabyte.clone()).await.expect(201);
    server.put(&link, "b", megabyte).await.expect(201);
    server.put(&link, "c", "x").await.refused(413);
    server.put(&link, "b", "x").await.expect(201);
    for path in ["c", "d", "e"] {
        server.put(&link, path, "x").await.expect(201);
    }
    let refused = server.put(&link, "f", "x").await.refused(413);
    assert!(refused.1.contains('5'), "{}", refused.1);
    for bad in ["..%2Fx", "a%2F%2Fb", "%2Fetc", "a%5Cb", "a%00", "%FF", ""] {
        let status = server.put(&link, bad, "x").await.status;
        assert_eq!(status, 400, "{bad}");
    }
    // what broke off leaves nothing behind
    let broken = stream::iter([
        Ok(Bytes::from_static(b"x")),
        Err(std::io::Error::other("gone")),
    ]);
    server
        .put(&link, "b", Body::from_stream(broken))
        .await
        .refused(503);
    let done = server
        .complete(&link, json!({"files": 5}))
        .await
        .expect(200);
    assert_eq!(done["bytes"], 1_000_004);
}

#[tokio::test]
async fn nobody_overwrites_what_they_do_not_know() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    let path = format!("/v1/artifacts/{id}/links");
    let upload = |based_on: u32| json!({"direction": "upload", "based_on": based_on});
    let first = server.post(&ada, &path, upload(1)).await.expect(201);
    let second = server.post(&ada, &path, upload(1)).await.expect(201);
    for link in [&first, &second] {
        server
            .put(&text(&link["url"]), "x.txt", "x")
            .await
            .expect(201);
    }
    server
        .complete(&text(&first["url"]), json!({}))
        .await
        .expect(200);
    let refused = server.complete(&text(&second["url"]), json!({})).await;
    let (_, message) = refused.refused(409);
    assert!(message.contains('2'), "names the version: {message}");
    server.post(&ada, &path, upload(1)).await.refused(409);
    let unsaid = server.post(&ada, &path, json!({"direction": "upload"}));
    let (_, message) = unsaid.await.refused(400);
    assert!(message.contains("based_on"), "{message}");
    let keep = json!({"direction": "upload", "based_on": 2, "keep_files": true});
    let keep = server.post(&ada, &path, keep).await.expect(201);
    server
        .put(&text(&keep["url"]), "y.txt", "y")
        .await
        .expect(201);
    let kept = server
        .complete(&text(&keep["url"]), json!({"files": 2}))
        .await;
    assert_eq!(kept.expect(200)["version"], 3);
}

#[tokio::test]
async fn a_link_to_an_old_version_is_for_editors() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.artifact(&ada, "Report").await;
    server.share(&ada, &id, to("ben"), "edit").await.expect(204);
    let current = server.read_link(&person("ben"), &id).await;
    server.fill(&ada, &id, &[("note.txt", "Again")]).await;
    let path = format!("/v1/artifacts/{id}/links");
    let old = json!({"direction": "read", "version": 1});
    let old = server.post(&person("ben"), &path, old).await.expect(201);
    let old = format!("{}/files/note.txt", text(&old["url"]));
    assert_eq!(server.fetch(&old, &[]).await.bytes, b"Hello");
    server.share(&ada, &id, to("ben"), "read").await.expect(204);
    server.fetch(&old, &[]).await.refused(403);
    // it was the current one when Ben got the link
    let current = format!("{current}/files/note.txt");
    assert_eq!(server.fetch(&current, &[]).await.bytes, b"Hello");
}

#[tokio::test]
async fn whoever_waits_too_long_for_a_turn_comes_back() {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.draft(&ada, "Report").await;
    let link = server.upload_link(&ada, &id).await;
    let turns = server.state.uploads.turns.acquire_many(4).await;
    let busy = server.put(&link, "a.txt", "a").await;
    drop(turns.expect("free"));
    assert_eq!(busy.header("retry-after"), "5");
    assert_eq!(busy.refused(503).0, "unavailable_error");
    server.put(&link, "a.txt", "a").await.expect(201);
}

#[tokio::test]
async fn a_crew_works_with_links() {
    let server = Server::new().await;
    let ops = crew("ops");
    let id = server.artifact(&ops, "Draft").await;
    let link = server.read_link(&ops, &id).await;
    server
        .fetch(&format!("{link}/files/note.txt"), &[])
        .await
        .expect(200);
    server
        .get(&person("ada"), &format!("/v1/artifacts/{id}"))
        .await
        .refused(403);
    server
        .send(&ops, "DELETE", "/v1/crews/ops", None)
        .await
        .expect(204);
    server
        .fetch(&format!("{link}/manifest.json"), &[])
        .await
        .refused(404);
}
