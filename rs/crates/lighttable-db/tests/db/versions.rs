//! Uploads and versions.

use lighttable_core::Error;
use lighttable_db::uploads::{Expected, Stored, digest_of};

use crate::common::{Bench, LIMITS, person};

const fn counts(files: u32, bytes: Option<u64>) -> Expected<'static> {
    Expected {
        files: Some(files),
        bytes,
        digest: None,
    }
}

#[tokio::test]
async fn a_version_is_seen_only_when_it_is_complete() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.create(&ada, "Report").await;
    let link = bench.upload_link(&ada, &id, false).await;
    let empty = bench.complete(&link).await;
    assert!(matches!(empty, Err(Error::Conflict(_))));
    bench.put(&link, "index.html", 10).await.expect("stored");
    bench.put(&link, "index.html", 20).await.expect("replaced");
    bench.put(&link, "chart.png", 5).await.expect("stored");
    assert!(bench.read(&id).await.current.is_none());

    let asking = bench.asking(&ada);
    let wrong = bench.db().complete(asking, &link, counts(3, None)).await;
    assert!(matches!(wrong, Err(Error::Conflict(_))));
    let right = bench
        .db()
        .complete(asking, &link, counts(2, Some(25)))
        .await;
    assert_eq!(right.expect("complete").number, 1);
    assert_eq!(bench.complete(&link).await.expect("again").number, 1);
    let late = bench.put(&link, "late.txt", 1).await;
    assert!(matches!(late, Err(Error::Conflict(_))));
    let current = bench.read(&id).await.current.expect("a version");
    assert_eq!((current.files, current.bytes), (2, 25));
    assert_eq!(current.start_path.as_deref(), Some("index.html"));
}

#[tokio::test]
async fn limits_and_names_are_checked() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.create(&ada, "Report").await;
    let link = bench.upload_link(&ada, &id, false).await;
    bench.put(&link, "a", 100).await.expect("stored");
    let too_much = bench.put(&link, "b", 51).await;
    assert!(matches!(too_much, Err(Error::TooLarge(_))));
    bench.put(&link, "a", 50).await.expect("a smaller one");
    bench.put(&link, "b", 51).await.expect("fits now");
    for bad in ["a/b", "../c", "/c"] {
        let refused = bench.put(&link, bad, 1).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{bad}");
    }
    bench.put(&link, "c/d", 1).await.expect("the third");
    let clash = bench.put(&link, "c", 1).await;
    assert!(clash.is_err(), "a folder already");
    let one_more = bench.put(&link, "e", 1).await;
    assert!(matches!(one_more, Err(Error::TooLarge(_))));
    assert_eq!(LIMITS.files, 3);
}

#[tokio::test]
async fn names_that_clash_are_noticed_when_they_come_at_once() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.create(&ada, "Report").await;
    let link = bench.upload_link(&ada, &id, false).await;
    let (asking, db) = (bench.asking(&ada), bench.db());
    let mut begun = Vec::new();
    for path in ["a", "a/b"] {
        let blob_id = db.begin_file(asking, &link, path, 1, &LIMITS).await;
        begun.push((path, blob_id.expect("nothing is there yet")));
    }
    let mut outcomes = Vec::new();
    for (path, blob_id) in begun {
        let stored = Stored {
            blob_id,
            size: 1,
            sha256: path.to_owned(),
        };
        let finished = db.finish_file(asking, &link, path, &stored, &LIMITS).await;
        outcomes.push(finished.is_ok());
    }
    assert_eq!(outcomes, [true, false]);
}

#[tokio::test]
async fn nobody_replaces_what_they_have_not_seen() {
    let bench = Bench::new().await;
    let (ada, bob) = (person("ada"), person("bob"));
    let id = bench.artifact(&ada, "Report").await;
    let edit = lighttable_core::access::Right::Edit;
    let to_bob = crate::common::to_person("bob");
    bench.share(&ada, &id, to_bob, edit).await.expect("shared");
    let slow = bench.upload_link(&ada, &id, false).await;
    bench.put(&slow, "index.html", 1).await.expect("stored");
    assert_eq!(bench.replace(&bob, &id, "index.html").await, 2);
    let refused = bench.complete(&slow).await.expect_err("bob was faster");
    let text = refused.to_string();
    assert!(text.contains("version 2 by BOB"), "{text}");
    let stale = bench
        .db()
        .upload_link(bench.asking(&ada), &id, Some(1), false);
    assert!(matches!(stale.await, Err(Error::Conflict(_))));
}

#[tokio::test]
async fn of_two_uploads_at_once_one_wins() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.artifact(&ada, "Report").await;
    for _ in 0..5 {
        let first = bench.upload_link(&ada, &id, true).await;
        let second = bench.upload_link(&ada, &id, true).await;
        let results = tokio::join!(bench.complete(&first), bench.complete(&second));
        assert!(results.0.is_ok() != results.1.is_ok(), "{results:?}");
    }
    let versions = bench.db().versions(&id).await.expect("versions");
    let numbers: Vec<u32> = versions.iter().map(|version| version.number).collect();
    assert_eq!(numbers, [6, 5, 4, 3, 2, 1]);
    assert!(versions[0].deleted_at.is_none() && versions[1].deleted_at.is_some());
}

#[tokio::test]
async fn old_versions_come_back_as_new_ones() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let asking = bench.asking(&ada);
    let id = bench.artifact(&ada, "Report").await;
    bench.replace(&ada, &id, "other.html").await;
    let db = bench.db();
    assert_eq!(db.restore(asking, &id, 1, 2).await.expect("restored"), 3);
    let files = db.files(&id, 3).await.expect("files");
    assert_eq!(files[0].path, "index.html");
    for refused in [
        db.restore(asking, &id, 3, 3).await,
        db.restore(asking, &id, 9, 3).await,
        db.restore(asking, &id, 2, 2).await,
    ] {
        assert!(refused.is_err());
    }
    assert!(db.delete_version(asking, &id, 3).await.is_err(), "current");
    db.delete_version(asking, &id, 2).await.expect("deleted");
    assert!(db.delete_version(asking, &id, 2).await.is_err());
    assert_eq!(
        bench.replace(&ada, &id, "x.html").await,
        4,
        "numbers never return"
    );
}

#[tokio::test]
async fn what_somebody_else_sent_through_the_link_is_not_completed() {
    let bench = Bench::new().await;
    let (db, ada) = (bench.db(), person("ada"));
    let id = bench.create(&ada, "Report").await;
    let link = bench.upload_link(&ada, &id, false).await;
    assert!(!link.keeps_files);
    bench.put(&link, "a.txt", 1).await.expect("stored");
    bench.put(&link, "b.txt", 2).await.expect("stored");
    let digest = async || {
        let files = db.files_of_version(&link.version_id).await;
        digest_of(&files.expect("files"))
    };
    let compared = digest().await;
    // as many files as before
    let removed = db.remove_file(bench.asking(&ada), &link, "b.txt").await;
    removed.expect("removed");
    bench.put(&link, "c.txt", 2).await.expect("stored");
    let complete = async |digest: &str| {
        let expected = Expected {
            digest: Some(digest),
            ..counts(2, Some(3))
        };
        db.complete(bench.asking(&ada), &link, expected).await
    };
    let mixed = complete(&compared).await;
    assert!(matches!(mixed, Err(Error::Conflict(_))), "{mixed:?}");
    assert!(bench.read(&id).await.current.is_none());
    let done = complete(&digest().await).await;
    assert_eq!(done.expect("complete").number, 1);
    assert!(bench.upload_link(&ada, &id, true).await.keeps_files);
}
