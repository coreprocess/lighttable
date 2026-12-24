//! Terms and cleaning up.

use std::time::Duration;

use lighttable_core::{Error, Timestamp, terms::Terms};

use crate::common::{Bench, crew, person};

const HOUR: Duration = Duration::from_secs(60 * 60);

#[tokio::test]
async fn what_expired_is_gone_with_its_files() {
    let bench = Bench::new().await;
    let id = bench.artifact(&person("ada"), "Report").await;
    let kept = bench.artifact(&person("ada"), "Other").await;
    assert!(bench.db().sweep(100).await.expect("swept").is_empty());
    bench
        .sql(
            "update artifacts set expires_at = now() - interval '1 minute' where id = $1",
            &id,
        )
        .await;
    let ended = bench.db().artifact(&id).await;
    assert!(
        matches!(
            ended,
            Err(Error::Ended {
                is_expired: true,
                ..
            })
        ),
        "at once"
    );
    let objects = bench.db().sweep(100).await.expect("swept");
    assert_eq!(objects.len(), 1);
    assert_eq!(
        bench.db().sweep(100).await.expect("swept"),
        objects,
        "until they are gone"
    );
    bench
        .db()
        .forget_objects(&objects)
        .await
        .expect("forgotten");
    assert!(bench.db().sweep(100).await.expect("swept").is_empty());
    let ended = bench.db().artifact(&id).await;
    assert!(matches!(
        ended,
        Err(Error::Ended {
            is_expired: true,
            ..
        })
    ));
    bench.read(&kept).await;
}

#[tokio::test]
async fn files_go_with_the_last_version_that_has_them() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.artifact(&ada, "Report").await;
    let link = bench.upload_link(&ada, &id, true).await;
    bench.put(&link, "second.txt", 1).await.expect("stored");
    bench.complete(&link).await.expect("complete");
    let asking = bench.asking(&ada);
    let db = bench.db();
    db.delete_version(asking, &id, 1).await.expect("deleted");
    assert!(
        db.sweep(100).await.expect("swept").is_empty(),
        "both files are in version 2"
    );
    bench.replace(&ada, &id, "third.txt").await;
    bench
        .sql(
            "update versions set ends_at = now() where artifact_id = $1 and number = 2",
            &id,
        )
        .await;
    assert_eq!(db.sweep(100).await.expect("swept").len(), 2);
    assert_eq!(db.versions(&id).await.expect("versions").len(), 1);
}

#[tokio::test]
async fn unchanged_files_are_stored_once() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.artifact(&ada, "Report").await;
    bench.replace(&ada, &id, "index.html").await;
    let db = bench.db();
    let left_over = db.sweep(100).await.expect("swept");
    assert_eq!(left_over.len(), 1, "what was uploaded again");
    db.forget_objects(&left_over).await.expect("forgotten");
    db.delete_version(bench.asking(&ada), &id, 1)
        .await
        .expect("deleted");
    assert!(db.sweep(100).await.expect("swept").is_empty());
    assert_eq!(db.files(&id, 2).await.expect("files").len(), 1);
}

#[tokio::test]
async fn other_terms_change_no_end_that_is_set() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let (asking, db) = (bench.asking(&ada), bench.db());
    let id = bench.artifact(&ada, "Report").await;
    bench.replace(&ada, &id, "second.html").await;
    let end = bench.read(&id).await.expires_at;
    let first = async || {
        let versions = db.versions(&id).await.expect("versions");
        versions.last().expect("the first").deleted_at
    };
    let promised = first().await;
    let terms = Terms {
        private_hours: 1,
        shared_days: 2,
        version_days: 0,
    };
    db.set_terms(&terms).await.expect("set");
    db.sweep(100).await.expect("swept");
    assert_eq!(first().await, promised);
    let extended = db.extend(asking, &id, None).await.expect("extended");
    assert_eq!(extended, end, "extending never shortens by itself");

    bench.replace(&ada, &id, "third.html").await;
    db.sweep(100).await.expect("swept");
    let left = db.versions(&id).await.expect("versions");
    let left: Vec<u32> = left.iter().map(|version| version.number).collect();
    assert_eq!(
        left,
        [3, 1],
        "the second one was replaced under the new terms"
    );
    // nothing stays longer than the artifact, neither do links
    let day = db.extend(asking, &id, Some(HOUR / 2)).await;
    let end = day.expect("shortened");
    assert_eq!(first().await, Some(end));
    let link = db.read_link(asking, &id, None).await.expect("a link");
    assert_eq!(link.expires_at, end);
}

#[tokio::test]
async fn a_link_to_an_old_version_ends_with_it() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.artifact(&ada, "Report").await;
    let link = bench.upload_link(&ada, &id, true).await;
    bench.complete(&link).await.expect("complete");
    bench
        .sql(
            "update versions set ends_at = now() + interval '5 minutes' where artifact_id = $1 and number = 1",
            &id,
        )
        .await;
    let old = bench.db().read_link(bench.asking(&ada), &id, Some(1)).await;
    assert!(old.expect("a link").expires_at <= Timestamp::now() + HOUR / 12);
    bench
        .sql(
            "update versions set ends_at = now() - interval '1 minute' where artifact_id = $1 and number = 1",
            &id,
        )
        .await;
    let over = bench.db().read_link(bench.asking(&ada), &id, Some(1)).await;
    assert!(matches!(over.err(), Some(Error::NotFound(_))));
}

#[tokio::test]
async fn uploads_nobody_completes_disappear() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.create(&ada, "Never").await;
    let link = bench.upload_link(&ada, &id, false).await;
    bench.put(&link, "a.txt", 1).await.expect("stored");
    bench
        .sql(
            "update versions set created_at = now() - interval '3 hours' where artifact_id = $1",
            &id,
        )
        .await;
    bench
        .sql(
            "update artifacts set created_at = now() - interval '3 hours' where id = $1",
            &id,
        )
        .await;
    assert_eq!(bench.db().sweep(100).await.expect("swept").len(), 1);
    assert!(matches!(
        bench.db().artifact(&id).await,
        Err(Error::NotFound(_))
    ));
}

#[tokio::test]
async fn an_end_moves_as_far_as_the_terms_allow() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.artifact(&ada, "Report").await;
    let extend = async |stay| {
        let end = bench.db().extend(bench.asking(&ada), &id, stay).await;
        end.expect("extended")
    };
    let is_near = |end: Timestamp, stay: Duration| {
        let expected = Timestamp::now() + stay;
        end > expected - HOUR && end < expected + HOUR
    };
    assert!(is_near(extend(Some(24 * HOUR)).await, 24 * HOUR));
    bench.replace(&ada, &id, "new.html").await;
    let restarted = bench.read(&id).await.expires_at;
    assert!(
        is_near(restarted, 90 * 24 * HOUR),
        "replacing starts the term again"
    );
    assert!(is_near(
        extend(Some(1000 * 24 * HOUR)).await,
        90 * 24 * HOUR
    ));

    let one = crew("one", None);
    let private = bench.artifact(&one, "Private").await;
    let end = bench.db().extend(bench.asking(&one), &private, None).await;
    assert!(is_near(end.expect("extended"), 24 * HOUR));
}

#[tokio::test]
async fn two_pods_sweep_side_by_side() {
    let bench = Bench::new().await;
    for number in 0..5 {
        let id = bench
            .artifact(&person("ada"), &format!("Report {number}"))
            .await;
        bench
            .sql("update artifacts set expires_at = now() where id = $1", &id)
            .await;
    }
    let other =
        lighttable_db::Db::connect(&bench.test_db.url, lighttable_db::testing::TestDb::cipher())
            .await
            .expect("connected");
    let (first, second) = tokio::join!(bench.db().sweep(100), other.sweep(100));
    let found = first
        .expect("swept")
        .len()
        .max(second.expect("swept").len());
    assert_eq!(found, 5);
}
