use std::collections::HashSet;

use lighttable_core::{
    Result,
    access::{Actor, Grant, Holder, Members, Person, Recipient, Right},
    artifact::Artifact,
    terms::Limits,
};
use lighttable_db::{
    Asking, Db,
    artifacts::New,
    links::Link,
    testing::TestDb,
    uploads::{Completed, Expected, Stored},
};

pub const LIMITS: Limits = Limits {
    file_bytes: 100,
    artifact_bytes: 150,
    files: 3,
};

pub fn person(id: &str) -> Actor {
    Actor::person(Person {
        id: id.to_owned(),
        name: id.to_uppercase(),
    })
}

/// A crew that a person started.
pub fn crew(id: &str, starter: Option<&str>) -> Actor {
    Actor {
        holder: Holder::Crew(id.to_owned()),
        name: format!("Crew {id}"),
        started_by: starter.map(|id| Person {
            id: id.to_owned(),
            name: id.to_uppercase(),
        }),
    }
}

pub fn grant(to: Recipient, right: Right) -> Grant {
    Grant {
        name: to.id().to_uppercase(),
        to,
        mail: None,
        right,
    }
}

pub fn to_person(id: &str) -> Recipient {
    Recipient::Person(id.to_owned())
}

pub struct Bench {
    pub test_db: TestDb,
    /// Ada belongs to the organisation and to the group `sales`.
    members: Members,
}

impl Bench {
    pub async fn new() -> Self {
        let mut members = Members::default();
        members.insert("ada", true, HashSet::from(["sales".to_owned()]));
        Self {
            test_db: TestDb::new().await,
            members,
        }
    }

    pub fn db(&self) -> &Db {
        &self.test_db.db
    }

    pub fn asking<'a>(&'a self, actor: &'a Actor) -> Asking<'a> {
        Asking {
            actor,
            members: &self.members,
        }
    }

    pub async fn create(&self, actor: &Actor, title: &str) -> String {
        let new = New {
            title,
            keep_hours: None,
            key: None,
        };
        let id = self.db().create_artifact(actor, new).await;
        id.expect("created")
    }

    pub async fn upload_link(&self, actor: &Actor, id: &str, keep_files: bool) -> Link {
        let asking = self.asking(actor);
        let current = self.read(id).await.current;
        let based_on = current.map(|version| version.number);
        let link = self
            .db()
            .upload_link(asking, id, based_on, keep_files)
            .await;
        self.used(&link.expect("a link").token).await
    }

    pub async fn used(&self, token: &str) -> Link {
        let link = self.db().link(token).await.expect("asked");
        link.expect("known")
    }

    /// Uploads a file of this size, as the server does around the store.
    pub async fn put(&self, link: &Link, path: &str, size: u64) -> Result<()> {
        let asking = self.asking(&link.issuer);
        let blob_id = self.db().begin_file(asking, link, path, size, &LIMITS);
        let stored = Stored {
            blob_id: blob_id.await?,
            size,
            // files are the same when their names and sizes are
            sha256: path.to_owned(),
        };
        let finished = self.db().finish_file(asking, link, path, &stored, &LIMITS);
        finished.await.map(|_| ())
    }

    pub async fn complete(&self, link: &Link) -> Result<Completed> {
        let asking = self.asking(&link.issuer);
        self.db().complete(asking, link, Expected::default()).await
    }

    /// Replaces an artifact by one file.
    pub async fn replace(&self, actor: &Actor, id: &str, path: &str) -> u32 {
        let link = self.upload_link(actor, id, false).await;
        self.put(&link, path, 10).await.expect("stored");
        self.complete(&link).await.expect("complete").number
    }

    /// An artifact with one file.
    pub async fn artifact(&self, actor: &Actor, title: &str) -> String {
        let id = self.create(actor, title).await;
        self.replace(actor, &id, "index.html").await;
        id
    }

    pub async fn share(&self, actor: &Actor, id: &str, to: Recipient, right: Right) -> Result<()> {
        let grant = grant(to, right);
        self.db().share(self.asking(actor), id, &grant).await
    }

    pub async fn read(&self, id: &str) -> Artifact {
        self.db().artifact(id).await.expect("there")
    }

    pub async fn right(&self, actor: &Actor, id: &str) -> Option<Right> {
        let facts = self.read(id).await.facts;
        facts.right_of(&actor.holder, &self.members)
    }

    /// Changes rows as time would.
    pub async fn sql(&self, query: &'static str, id: &str) {
        let pool = sqlx::PgPool::connect(&self.test_db.url).await;
        let pool = pool.expect("connected");
        let done = sqlx::query(query).bind(id).execute(&pool).await;
        done.expect("executed");
        pool.close().await;
    }
}
