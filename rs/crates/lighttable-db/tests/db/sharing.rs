//! Who gets which right, and that somebody always looks after what people can open.

use std::{collections::HashSet, time::Duration};

use lighttable_core::{
    Error, Timestamp,
    access::{Recipient, Right},
    directory::DirectoryPerson,
};
use lighttable_db::{
    Db,
    artifacts::{Cursor, New, Query, View},
    crews::Receiver,
    testing::TestDb,
};

use crate::common::{Bench, crew, person, to_person};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn is_in(end: Timestamp, days: u32) -> bool {
    let expected = Timestamp::now() + DAY * days;
    end > expected - Duration::from_secs(60) && end < expected + Duration::from_secs(60)
}

const EVERYTHING: Query<'_> = Query {
    text: "",
    after: None,
    limit: 100,
};

#[tokio::test]
async fn what_a_crew_makes_is_private_until_it_shares_it() {
    let bench = Bench::new().await;
    let maker = crew("one", Some("ada"));
    let id = bench.artifact(&maker, "Report").await;
    assert!(is_in(bench.read(&id).await.expires_at, 1));
    assert_eq!(bench.right(&person("ada"), &id).await, None);

    let reader = bench.share(&maker, &id, to_person("bob"), Right::Read);
    reader.await.expect("shared");
    let artifact = bench.read(&id).await;
    assert!(is_in(artifact.expires_at, 90));
    assert_eq!(
        bench.right(&person("ada"), &id).await,
        Some(Right::Edit),
        "who started the crew looks after it"
    );
    assert_eq!(artifact.owner_id.as_deref(), Some("ada"));
    assert_eq!(bench.right(&person("bob"), &id).await, Some(Right::Read));
}

#[tokio::test]
async fn an_editor_named_by_the_crew_is_enough() {
    let bench = Bench::new().await;
    let maker = crew("one", Some("ada"));
    let id = bench.artifact(&maker, "Report").await;
    let shared = bench.share(&maker, &id, to_person("bob"), Right::Edit);
    shared.await.expect("shared");
    assert_eq!(bench.right(&person("ada"), &id).await, None);
    assert_eq!(bench.read(&id).await.owner_id.as_deref(), Some("bob"));

    let nobodys = crew("two", None);
    let id = bench.artifact(&nobodys, "Report").await;
    let refused = bench.share(&nobodys, &id, Recipient::Organisation, Right::Read);
    assert!(matches!(refused.await, Err(Error::Invalid(_))));
    assert!(
        bench.read(&id).await.facts.grants.len() == 1,
        "nothing changed"
    );
}

#[tokio::test]
async fn the_last_editor_stays() {
    let bench = Bench::new().await;
    let ada = person("ada");
    let id = bench.artifact(&ada, "Plan").await;
    let group = Recipient::Group("sales".to_owned());
    bench
        .share(&ada, &id, group, Right::Edit)
        .await
        .expect("shared");
    let down = bench.share(&ada, &id, to_person("ada"), Right::Read).await;
    assert!(
        matches!(down, Err(Error::Conflict(_))),
        "a group is no editor"
    );
    let asking = bench.asking(&ada);
    let gone = bench.db().unshare(asking, &id, &to_person("ada")).await;
    assert!(matches!(gone, Err(Error::Conflict(_))));
    let organisation = bench.share(&ada, &id, Recipient::Organisation, Right::Edit);
    assert!(matches!(organisation.await, Err(Error::Invalid(_))));

    let bob = bench.share(&ada, &id, to_person("bob"), Right::Edit);
    bob.await.expect("shared");
    let gone = bench.db().unshare(asking, &id, &to_person("ada")).await;
    gone.expect("somebody else looks after it now");
}

#[tokio::test]
async fn readers_change_nothing_and_strangers_see_nothing() {
    let bench = Bench::new().await;
    let (ada, bob, eve) = (person("ada"), person("bob"), person("eve"));
    let id = bench.artifact(&ada, "Plan").await;
    bench
        .share(&ada, &id, to_person("bob"), Right::Read)
        .await
        .expect("shared");
    let db = bench.db();
    for actor in [&bob, &eve, &crew("one", Some("ada"))] {
        let asking = bench.asking(actor);
        let forbidden = [
            db.set_title(asking, &id, "Mine").await,
            db.extend(asking, &id, None).await.map(|_| ()),
            db.delete_artifact(asking, &id).await,
            db.restore(asking, &id, 1, 1).await.map(|_| ()),
            db.delete_version(asking, &id, 1).await,
            db.upload_link(asking, &id, None, false).await.map(|_| ()),
            db.unshare(asking, &id, &to_person("ada")).await,
            bench.share(actor, &id, to_person("eve"), Right::Edit).await,
        ];
        for result in forbidden {
            assert!(matches!(result, Err(Error::Forbidden(_))), "{result:?}");
        }
    }
    assert!(db.read_link(bench.asking(&bob), &id, None).await.is_ok());
    let stranger = db.read_link(bench.asking(&eve), &id, None).await.err();
    assert!(matches!(stranger, Some(Error::Forbidden(_))));
}

#[tokio::test]
async fn lists_hold_what_the_person_can_open() {
    let bench = Bench::new().await;
    let (ada, bob) = (person("ada"), person("bob"));
    let own = bench.artifact(&ada, "Own plan").await;
    let direct = bench.artifact(&bob, "Direct 100% plan").await;
    bench
        .share(&bob, &direct, to_person("ada"), Right::Read)
        .await
        .expect("shared");
    let grouped = bench.artifact(&bob, "Grouped").await;
    let group = Recipient::Group("sales".to_owned());
    bench
        .share(&bob, &grouped, group, Right::Read)
        .await
        .expect("shared");
    let everyone = bench.artifact(&bob, "Everyone").await;
    let organisation = Recipient::Organisation;
    bench
        .share(&bob, &everyone, organisation, Right::Read)
        .await
        .expect("shared");
    bench.artifact(&bob, "Secret").await;
    bench.create(&bob, "Empty").await;

    let groups = bench.db().groups_in_use().await.expect("groups");
    assert_eq!(groups, HashSet::from(["sales".to_owned()]));
    let list = async |view, query| {
        let found = bench.db().artifacts_of_person("ada", &groups, view, query);
        let found = found.await.expect("a list").into_iter();
        found.map(|artifact| artifact.id).collect::<Vec<_>>()
    };
    assert_eq!(list(View::Mine, EVERYTHING).await, [own.as_str()]);
    let shared = [everyone.as_str(), &grouped, &direct];
    assert_eq!(list(View::Shared, EVERYTHING).await, shared);
    let all = list(View::All, EVERYTHING).await;
    assert_eq!(all.len(), 4);
    let found = Query {
        text: "100% PLAN",
        ..EVERYTHING
    };
    assert_eq!(list(View::All, found).await, [direct.as_str()]);
    let second = bench.read(&all[1]).await;
    let place = Cursor {
        changed_at: second.changed_at,
        id: second.id,
    };
    assert_eq!(place.to_string().parse::<Cursor>().expect("a place"), place);
    // the place stays when the artifact there is gone
    bench
        .db()
        .delete_as_admin(&place.id)
        .await
        .expect("deleted");
    let page = Query {
        after: Some(place),
        limit: 1,
        ..EVERYTHING
    };
    assert_eq!(list(View::All, page).await, all[2..3]);
}

#[tokio::test]
async fn repeating_a_request_creates_nothing_new() {
    let bench = Bench::new().await;
    let maker = crew("one", None);
    let create = async |actor, key| {
        let new = New {
            title: "Report",
            keep_hours: Some(2),
            key: Some(key),
        };
        bench
            .db()
            .create_artifact(actor, new)
            .await
            .expect("created")
    };
    let first = create(&maker, "call-1").await;
    assert_eq!(create(&maker, "call-1").await, first);
    assert_ne!(create(&maker, "call-2").await, first);
    assert_ne!(create(&crew("two", None), "call-1").await, first);
}

#[tokio::test]
async fn admins_find_what_nobody_looks_after() {
    let bench = Bench::new().await;
    let (ada, bob) = (person("ada"), person("bob"));
    let id = bench.artifact(&bob, "Bob's").await;
    bench.artifact(&ada, "Ada's").await;
    bench.artifact(&crew("one", None), "Private").await;
    let db = bench.db();
    let left = async || {
        let left = db.overview(EVERYTHING, true).await.expect("a list");
        left.into_iter()
            .map(|artifact| artifact.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        db.overview(EVERYTHING, false).await.expect("a list").len(),
        3
    );
    assert!(left().await.is_empty());
    db.set_checked("bob", None).await.expect("noted");
    assert_eq!(left().await, [id.as_str()]);
    let eve = DirectoryPerson {
        id: "eve".to_owned(),
        name: "Eve".to_owned(),
        mail: None,
        is_guest: false,
    };
    db.transfer("eve", &id, &eve).await.expect("transferred");
    assert!(left().await.is_empty());
    assert_eq!(bench.right(&bob, &id).await, None);
    assert_eq!(bench.right(&person("eve"), &id).await, Some(Right::Edit));
    let ada = DirectoryPerson {
        id: "ada".to_owned(),
        name: "Ada".to_owned(),
        ..eve
    };
    let taken = db.transfer("ada", &id, &ada).await;
    assert!(
        matches!(taken, Err(Error::Conflict(_))),
        "Eve looks after it"
    );
}

#[tokio::test]
async fn admins_see_how_many_can_open_it() {
    let bench = Bench::new().await;
    let (ada, bob) = (person("ada"), person("bob"));
    let id = bench.artifact(&ada, "Plan").await;
    for to in [
        to_person("bob"),
        to_person("eve"),
        Recipient::Organisation,
        Recipient::Crew("one".to_owned()),
    ] {
        let shared = bench.share(&ada, &id, to, Right::Read).await;
        shared.expect("shared");
    }
    // one of them has it already, and what Bob gives ends with his account
    for (sender, crew_id) in [(&ada, "one"), (&ada, "two"), (&bob, "three")] {
        let to = Receiver {
            id: crew_id,
            name: crew_id,
        };
        let passed = bench.db().pass(bench.asking(sender), &id, &to, Right::Read);
        passed.await.expect("passed");
    }
    let others = async || {
        let all = bench.db().overview(EVERYTHING, false).await;
        all.expect("a list")[0].recipients
    };
    assert_eq!(others().await, 6);
    bench.db().set_checked("bob", None).await.expect("noted");
    assert_eq!(others().await, 4);
    // he signs in again
    let who = to_person("bob");
    let back = bench.db().note_principal(&who, "Bob", None);
    back.await.expect("noted");
    assert_eq!(others().await, 6);
    // he can open it only as one of the organisation now, and what he gave goes on; then it ends as well
    for (from, left) in [(who, 5), (Recipient::Organisation, 3)] {
        let taken = bench.db().unshare(bench.asking(&ada), &id, &from).await;
        taken.expect("taken away");
        assert_eq!(others().await, left);
    }
}

#[tokio::test]
async fn of_two_editors_who_leave_at_once_one_stays() {
    let bench = Bench::new().await;
    let (ada, bob) = (person("ada"), person("bob"));
    let other = Db::connect(&bench.test_db.url, TestDb::cipher()).await;
    let other = other.expect("connected");
    for round in 0..5 {
        let id = bench.artifact(&ada, &format!("Plan {round}")).await;
        let shared = bench.share(&ada, &id, to_person("bob"), Right::Edit);
        shared.await.expect("shared");
        let (first, second) = (to_person("ada"), to_person("bob"));
        let left = tokio::join!(
            bench.db().unshare(bench.asking(&ada), &id, &first),
            other.unshare(bench.asking(&bob), &id, &second)
        );
        assert!(left.0.is_ok() != left.1.is_ok(), "{left:?}");
        assert!(bench.read(&id).await.facts.has_editor());
    }
}

#[tokio::test]
async fn whoever_comes_back_counts_again() {
    let bench = Bench::new().await;
    let (ada, bob) = (person("ada"), person("bob"));
    let db = bench.db();
    let id = bench.artifact(&bob, "Plan").await;
    db.set_checked("bob", None).await.expect("noted");
    assert!(!bench.read(&id).await.facts.has_editor());
    // chosen from the directory, so he has an account: he stays the one who looks after it
    let lowered = bench.share(&bob, &id, to_person("bob"), Right::Read).await;
    assert!(matches!(lowered, Err(Error::Conflict(_))), "{lowered:?}");
    let shared = bench.share(&bob, &id, to_person("bob"), Right::Edit).await;
    shared.expect("shared");
    assert!(bench.read(&id).await.facts.has_editor());
    db.set_checked("bob", None).await.expect("noted");
    db.note_return("bob").await.expect("noted");
    assert!(bench.read(&id).await.facts.has_editor());

    // somebody who only gave something to a crew is looked up as well
    let group = Recipient::Group("team".to_owned());
    let id = bench.artifact(&ada, "Report").await;
    bench
        .share(&ada, &id, group, Right::Read)
        .await
        .expect("shared");
    let to = Receiver {
        id: "one",
        name: "one",
    };
    let shared = bench.share(&ada, &id, to_person("eve"), Right::Read).await;
    shared.expect("shared");
    let eve = person("eve");
    let passed = db.pass(bench.asking(&eve), &id, &to, Right::Read).await;
    passed.expect("passed");
    let taken = db.unshare(bench.asking(&ada), &id, &to_person("eve")).await;
    taken.expect("taken away");
    let asked = db.claim_people_to_check(Duration::ZERO, 50).await;
    assert!(asked.expect("a list").contains(&"eve".to_owned()));
}

#[tokio::test]
async fn admins_do_not_take_what_others_may_edit() {
    let bench = Bench::new().await;
    let bob = person("bob");
    let db = bench.db();
    let to = |id: &str| DirectoryPerson {
        id: id.to_owned(),
        name: id.to_owned(),
        mail: None,
        is_guest: false,
    };
    let private = bench.artifact(&crew("one", None), "Private").await;
    let taken = db.transfer("eve", &private, &to("eve")).await;
    assert!(matches!(taken, Err(Error::Conflict(_))), "{taken:?}");

    let id = bench.artifact(&bob, "Plan").await;
    let group = Recipient::Group("team".to_owned());
    let shared = bench.share(&bob, &id, group.clone(), Right::Edit).await;
    shared.expect("shared");
    db.set_checked("bob", None).await.expect("noted");
    let taken = db.transfer("eve", &id, &to("eve")).await;
    assert!(matches!(taken, Err(Error::Conflict(_))), "{taken:?}");
    db.transfer("eve", &id, &to("ada")).await.expect("handed");
}
