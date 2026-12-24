//! What crews get in messages.

use lighttable_core::{Error, access::Right};
use lighttable_db::crews::Receiver;

use crate::common::{Bench, crew, person, to_person};

const ONE: Receiver<'_> = Receiver {
    id: "one",
    name: "Crew one",
};

#[tokio::test]
async fn an_address_gives_what_the_sender_has() {
    let bench = Bench::new().await;
    let (ada, bob, one) = (person("ada"), person("bob"), crew("one", Some("bob")));
    let id = bench.artifact(&ada, "Plan").await;
    bench
        .share(&ada, &id, to_person("bob"), Right::Read)
        .await
        .expect("shared");
    let db = bench.db();
    let too_much = db.pass(bench.asking(&bob), &id, &ONE, Right::Edit).await;
    assert!(matches!(too_much, Err(Error::Forbidden(_))));
    let stranger = db
        .pass(bench.asking(&person("eve")), &id, &ONE, Right::Read)
        .await;
    assert!(matches!(stranger, Err(Error::Forbidden(_))));
    db.pass(bench.asking(&bob), &id, &ONE, Right::Read)
        .await
        .expect("given");
    assert_eq!(bench.right(&one, &id).await, Some(Right::Read));
    db.pass(bench.asking(&ada), &id, &ONE, Right::Edit)
        .await
        .expect("given");
    db.pass(bench.asking(&ada), &id, &ONE, Right::Read)
        .await
        .expect("given");
    assert_eq!(
        bench.right(&one, &id).await,
        Some(Right::Edit),
        "the stronger one stays"
    );

    let link = db
        .read_link(bench.asking(&one), &id, None)
        .await
        .expect("a link");
    let link = bench.used(&link.token).await;
    db.unshare(
        bench.asking(&ada),
        &id,
        &lighttable_core::access::Recipient::Crew("one".to_owned()),
    )
    .await
    .expect("taken away");
    assert_eq!(
        bench.right(&link.issuer, &id).await,
        None,
        "links die with it"
    );
}

#[tokio::test]
async fn a_crew_that_goes_takes_only_what_is_its_own() {
    let bench = Bench::new().await;
    let one = crew("one", Some("ada"));
    let private = bench.artifact(&one, "Private").await;
    let shared = bench.artifact(&one, "Shared").await;
    bench
        .share(&one, &shared, to_person("ada"), Right::Edit)
        .await
        .expect("shared");
    let given = bench.artifact(&person("bob"), "Given").await;
    let db = bench.db();
    let bob = person("bob");
    db.pass(bench.asking(&bob), &given, &ONE, Right::Edit)
        .await
        .expect("given");
    db.forget_crew("one").await.expect("forgotten");
    db.forget_crew("one").await.expect("again");
    assert!(matches!(
        db.artifact(&private).await,
        Err(Error::Ended {
            is_expired: false,
            ..
        })
    ));
    assert_eq!(
        bench.right(&person("ada"), &shared).await,
        Some(Right::Edit)
    );
    for id in [&shared, &given] {
        assert_eq!(bench.right(&one, id).await, None);
    }
    assert!(
        db.artifacts_of_crew("one")
            .await
            .expect("a list")
            .is_empty()
    );
}
