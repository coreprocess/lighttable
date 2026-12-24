//! Files for browsers.

use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::json;

use crate::common::{Answer, Server, person, text, to};

struct Sight {
    server: Server,
    id: String,
    base: String,
}

async fn sight(files: &[(&str, &str)]) -> Sight {
    let server = Server::new().await;
    let ada = person("ada");
    let id = server.draft(&ada, "Report / November").await;
    server.fill(&ada, &id, files).await;
    server.share(&ada, &id, to("ben"), "read").await.expect(204);
    let base = look(&server, "ben", &id).await;
    Sight { server, id, base }
}

async fn look(server: &Server, who: &str, id: &str) -> String {
    let path = format!("/v1/artifacts/{id}/view");
    let sight = server
        .post(&person(who), &path, json!({}))
        .await
        .expect(200);
    text(&sight["base"])
}

impl Sight {
    /// As the page's frame loads it.
    async fn file(&self, path: &str) -> Answer {
        self.server
            .fetch(
                &format!("{}files/{path}", self.base),
                &[("sec-fetch-dest", "iframe")],
            )
            .await
    }
}

#[tokio::test]
async fn a_report_is_isolated() {
    let page = "<!doctype html><script src=\"app.js\"></script>";
    let sight = sight(&[
        ("index.html", page),
        ("app.js", "1"),
        ("a.csv", "a;b"),
        ("a.svg", "<svg/>"),
    ])
    .await;
    let shown = sight.file("index.html").await;
    assert_eq!(shown.status, 200);
    let body = String::from_utf8(shown.bytes.clone()).expect("text");
    let hook = "<!doctype html><script src=\"/content/hook.js\"></script><script src=\"app.js\">";
    assert!(body.starts_with(hook), "{body}");
    assert_eq!(shown.header("content-length"), body.len().to_string());
    for path in ["index.html", "app.js", "a.csv", "a.svg"] {
        let answer = sight.file(path).await;
        let policy = answer.header("content-security-policy").to_owned();
        assert!(
            policy.starts_with("sandbox allow-scripts; default-src 'none';"),
            "{path}: {policy}"
        );
        assert!(!policy.contains("allow-same-origin") && policy.contains("form-action 'none'"));
        // every source is this artifact's own directory, or written into the page
        let own = format!("http://localhost:8080{}files/", sight.base);
        let sources = policy.split([' ', ';']).filter(|part| part.contains("://"));
        for source in sources {
            assert!(
                source == own || source.ends_with("/content/hook.js"),
                "{source}"
            );
        }
        assert_eq!(answer.header("x-content-type-options"), "nosniff");
        assert_eq!(answer.header("referrer-policy"), "no-referrer");
    }
    // a tab of its own is no frame of Lighttable's
    let url = format!("{}files/index.html", sight.base);
    // nor may it be one when the browser does not say what it loads
    for headers in [&[("sec-fetch-dest", "document")][..], &[]] {
        let alone = sight.server.fetch(&url, headers).await;
        assert!(
            alone
                .header("content-disposition")
                .starts_with("attachment")
        );
        assert_eq!(alone.bytes, page.as_bytes(), "saved as it was uploaded");
    }
    assert!(!shown.headers.contains_key("content-disposition"));
    // a table is shown, and a page that loads it still learns what it is
    let shown = sight.file("a.csv").await;
    assert_eq!(shown.header("content-type"), "text/plain; charset=utf-8");
    let url = format!("{}files/a.csv", sight.base);
    let loaded = sight.server.fetch(&url, &[("sec-fetch-dest", "empty")]);
    let loaded = loaded.await;
    assert_eq!(loaded.header("content-type"), "text/csv; charset=utf-8");
    assert_eq!(loaded.header("vary"), "sec-fetch-dest");
    let hook = sight.server.fetch("/content/hook.js", &[]).await;
    assert_eq!(
        hook.header("content-type"),
        "text/javascript; charset=utf-8"
    );
}

#[tokio::test]
async fn scripts_run_only_behind_the_hook() {
    let hidden = format!("<!--{}--><!doctype html>", " ".repeat(20_000));
    let files = [
        ("a.html", "<p>"),
        ("b.html", hidden.as_str()),
        ("c.xml", "<html xmlns=\"http://www.w3.org/1999/xhtml\"/>"),
        ("d.svg", "<svg/>"),
    ];
    let sight = sight(&files).await;
    for (path, may_run) in [
        ("a.html", true),
        ("b.html", false),
        ("c.xml", false),
        ("d.svg", false),
    ] {
        let answer = sight.file(path).await;
        let policy = answer.header("content-security-policy");
        assert_eq!(!policy.contains("script-src 'none'"), may_run, "{path}");
    }
}

#[tokio::test]
async fn what_a_browser_cannot_show_is_saved() {
    let sight = sight(&[("a.pdf", "%PDF"), ("Übersicht.xlsx", "x"), ("a.txt", "ä")]).await;
    let pdf = sight.file("a.pdf").await;
    assert_eq!(pdf.header("content-type"), "application/pdf");
    assert!(
        !pdf.header("content-security-policy").contains("sandbox"),
        "its viewer needs that"
    );
    assert!(!pdf.headers.contains_key("content-disposition"));
    let sheet = sight.file("%C3%9Cbersicht.xlsx").await;
    let name = "attachment; filename*=UTF-8''%C3%9Cbersicht.xlsx";
    assert_eq!(sheet.header("content-disposition"), name);
    let text = sight.file("a.txt").await;
    assert_eq!(text.header("content-type"), "text/plain; charset=utf-8");
    assert!(!text.headers.contains_key("content-disposition"));
    let saved = sight.file("a.txt?download").await;
    assert!(
        saved
            .header("content-disposition")
            .starts_with("attachment")
    );
}

#[tokio::test]
async fn all_files_come_in_one_archive() {
    let sight = sight(&[("index.html", "<p>Hello"), ("data/Größe.csv", "a;b")]).await;
    let archive = sight
        .server
        .fetch(&format!("{}all.zip", sight.base), &[])
        .await;
    assert_eq!(archive.header("content-type"), "application/zip");
    let name = "attachment; filename*=UTF-8''Report%20-%20November.zip";
    assert_eq!(archive.header("content-disposition"), name);
    let archive = async_zip::base::read::mem::ZipFileReader::new(archive.bytes).await;
    let archive = archive.expect("an archive");
    let mut files = Vec::new();
    for (index, entry) in archive.file().entries().iter().enumerate() {
        let name = entry.filename().as_str().expect("text").to_owned();
        let mut content = String::new();
        let mut reader = archive.reader_with_entry(index).await.expect("an entry");
        let read = reader.read_to_string_checked(&mut content).await;
        read.expect("intact");
        files.push((name, content));
    }
    let expected = [("data/Größe.csv", "a;b"), ("index.html", "<p>Hello")];
    assert_eq!(
        files,
        expected.map(|(name, content)| (name.to_owned(), content.to_owned()))
    );
}

#[tokio::test]
async fn half_an_archive_is_no_answer() {
    let sight = sight(&[("a.txt", "Hello")]).await;
    let server = &sight.server;
    let version = server.state.db.version_id(&sight.id, 1).await;
    let version = version.expect("asked").expect("there");
    let file = server.state.db.stored_file(&version, "a.txt").await;
    let (_, object) = file.expect("asked").expect("there");
    server.state.store.delete(&[object]).await;
    let request = Request::get(format!("{}all.zip", sight.base)).body(Body::empty());
    let answer = server.raw(request.expect("a request")).await;
    let read = to_bytes(answer.into_body(), usize::MAX).await;
    assert!(read.is_err(), "the answer breaks off");
}

#[tokio::test]
async fn an_address_ends_with_the_right() {
    let sight = sight(&[("a.txt", "One")]).await;
    let (ada, ben) = (person("ada"), person("ben"));
    let server = &sight.server;
    let id = &sight.id;
    // another pod, and a page that was opened before the replacement
    let elsewhere = server.another();
    server.fill(&ada, id, &[("a.txt", "Two")]).await;
    let old = elsewhere
        .fetch(&format!("{}files/a.txt", sight.base), &[])
        .await;
    assert_eq!(old.bytes, b"One");
    let now = look(server, "ben", id).await;
    let now = server.fetch(&format!("{now}files/a.txt"), &[]).await;
    assert_eq!(now.bytes, b"Two");
    let view = format!("/v1/artifacts/{id}/view");
    server
        .post(&ben, &view, json!({"version": 1}))
        .await
        .refused(403);
    let first = server
        .post(&ada, &view, json!({"version": 1}))
        .await
        .expect(200);
    assert_eq!(first["version"]["number"], 1);
    // an old version is only for editors, also when it is open already
    server.share(&ada, id, to("ben"), "edit").await.expect(204);
    let first = server.post(&ben, &view, json!({"version": 1})).await;
    let first = format!("{}files/a.txt", text(&first.expect(200)["base"]));
    assert_eq!(server.fetch(&first, &[]).await.bytes, b"One");
    server.share(&ada, id, to("ben"), "read").await.expect(204);
    server.fetch(&first, &[]).await.refused(403);
    server
        .post(&ada, &view, json!({"version": 9}))
        .await
        .refused(404);

    let path = format!("/v1/artifacts/{id}/grants?kind=person&id=ben");
    server.send(&ada, "DELETE", &path, None).await.expect(204);
    sight.file("a.txt").await.refused(403);
    let archive = format!("{}all.zip", sight.base);
    server.fetch(&archive, &[]).await.refused(403);
    let changed = sight.base.replace("/content/", "/content/A");
    server
        .fetch(&format!("{changed}files/a.txt"), &[])
        .await
        .refused(404);
}
