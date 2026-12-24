//! What people, services and local agents can do with artifacts. The API and the MCP server both work through this.

use std::{collections::HashSet, time::Duration};

use lighttable_core::{
    Error, Timestamp,
    access::{Actor, Grant, Holder, Person, Recipient, Right},
    artifact::{Artifact, Version},
    directory::DirectoryPerson,
    id::{Kind, is_id},
};
use lighttable_db::{
    Asking,
    artifacts::{Cursor, New, Query, View},
    links::NewLink,
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    AppState,
    access::{self, Opened, no_access},
    error::{ApiError, ApiResult, ErrorKind},
    identity::Caller,
    shape::{Details, Summary},
};

const HOUR: Duration = Duration::from_secs(60 * 60);

/// Writes down who did what with which artifact; never what is in it.
pub fn note(action: &'static str, id: &str, actor: &Actor) {
    tracing::info!(
        target: "audit",
        action,
        artifact = id,
        who = actor.holder.kind(),
        id = actor.holder.id(),
    );
}

/// A link for a program. It has no `Debug`, so that the secret cannot end up in a log.
#[derive(Serialize, ToSchema)]
pub struct Link {
    /// The address with the secret in it.
    pub url: String,
    pub expires_at: Timestamp,
    /// The version it reads, or the one an upload will replace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
}

impl Link {
    fn new(state: &AppState, link: NewLink) -> Self {
        Self {
            url: state.config.address(&format!("/l/{}", link.token)).into(),
            expires_at: link.expires_at,
            version: link.version,
        }
    }
}

/// Text that is no ID names no artifact.
fn check_id(id: &str) -> ApiResult<()> {
    if is_id(Kind::Artifact, id) {
        return Ok(());
    }
    Err(Error::not_found("The artifact").into())
}

async fn open(state: &AppState, caller: &Caller, id: &str, right: Right) -> ApiResult<Opened> {
    check_id(id)?;
    access::open(state, caller, id, right).await
}

/// A part of a list.
pub struct Listed {
    pub summaries: Vec<Summary>,
    /// Where the next part begins; nothing after the last one.
    pub next: Option<Cursor>,
    /// The directory did not answer, so artifacts that were shared with a group can be missing.
    pub is_incomplete: bool,
}

/// The artifacts the caller can open, the ones changed last first.
pub async fn list(
    state: &AppState,
    caller: &Caller,
    view: View,
    query: Query<'_>,
) -> ApiResult<Listed> {
    let limit = query.limit as usize;
    let (mut next, mut is_incomplete) = (None, false);
    let holder = &caller.actor.holder;
    let artifacts = match holder {
        Holder::Person(id) => {
            let groups = state.db.groups_in_use().await?;
            let groups = if groups.is_empty() {
                groups
            } else {
                let found = state.directory.groups_of(id, &groups).await;
                found.unwrap_or_else(|error| {
                    tracing::warn!(%error, "a list was made without the directory");
                    is_incomplete = true;
                    HashSet::new()
                })
            };
            let found = state
                .db
                .artifacts_of_person(id, &groups, view, query)
                .await?;
            let last = found.last().filter(|_| found.len() == limit);
            next = last.map(|artifact| Cursor {
                changed_at: artifact.changed_at,
                id: artifact.id.clone(),
            });
            found
        }
        Holder::Crew(id) => {
            let text = query.text.to_lowercase();
            let all = state.db.artifacts_of_crew(id).await?;
            all.into_iter()
                .filter(|artifact| artifact.title.to_lowercase().contains(&text))
                .collect()
        }
    };
    let mut summaries = Vec::with_capacity(artifacts.len());
    for artifact in artifacts {
        match summary(state, caller, artifact).await {
            Ok(summary) => summaries.extend(summary),
            Err(error) if error.kind() == ErrorKind::UnavailableError => is_incomplete = true,
            Err(error) => return Err(error),
        }
    }
    Ok(Listed {
        summaries,
        next,
        is_incomplete,
    })
}

async fn summary(
    state: &AppState,
    caller: &Caller,
    artifact: Artifact,
) -> ApiResult<Option<Summary>> {
    let holder = &caller.actor.holder;
    let members = access::members(
        state,
        &artifact.facts,
        holder,
        caller.is_member,
        Right::Read,
        false,
    )
    .await?;
    Ok(Summary::of(&state.config, artifact, holder, &members))
}

pub async fn details(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Details> {
    let opened = open(state, caller, id, Right::Read).await?;
    let files = match &opened.artifact.current {
        Some(version) => state.db.files(id, version.number).await?,
        None => Vec::new(),
    };
    let holder = &caller.actor.holder;
    let summary = Summary::of(&state.config, opened.artifact, holder, &opened.members);
    Ok(Details {
        summary: summary.ok_or_else(no_access)?,
        files,
    })
}

pub async fn create(state: &AppState, caller: &Caller, new: New<'_>) -> ApiResult<Summary> {
    // whom a service acts for did not sign in here
    if let (Holder::Person(id), false) = (&caller.actor.holder, caller.is_member) {
        member(state, id).await?;
    }
    let id = state.db.create_artifact(&caller.actor, new).await?;
    note("create", &id, &caller.actor);
    let artifact = state.db.artifact(&id).await?;
    summary(state, caller, artifact)
        .await?
        .ok_or_else(no_access)
}

pub async fn set_title(state: &AppState, caller: &Caller, id: &str, title: &str) -> ApiResult<()> {
    let opened = open(state, caller, id, Right::Edit).await?;
    state
        .db
        .set_title(opened.asking(&caller.actor), id, title)
        .await?;
    note("rename", id, &caller.actor);
    Ok(())
}

/// Moves the end to this many hours from now, or as far as possible.
pub async fn extend(
    state: &AppState,
    caller: &Caller,
    id: &str,
    hours: Option<u32>,
) -> ApiResult<Timestamp> {
    if hours == Some(0) {
        return Err(ApiError::invalid("An artifact stays at least one hour."));
    }
    let opened = open(state, caller, id, Right::Edit).await?;
    let stay = hours.map(|hours| HOUR * hours);
    let end = state
        .db
        .extend(opened.asking(&caller.actor), id, stay)
        .await?;
    note("extend", id, &caller.actor);
    Ok(end)
}

pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<()> {
    let opened = open(state, caller, id, Right::Edit).await?;
    state
        .db
        .delete_artifact(opened.asking(&caller.actor), id)
        .await?;
    note("delete", id, &caller.actor);
    Ok(())
}

pub async fn read_link(
    state: &AppState,
    caller: &Caller,
    id: &str,
    version: Option<u32>,
) -> ApiResult<Link> {
    let opened = open(state, caller, id, Right::Read).await?;
    let link = state
        .db
        .read_link(opened.asking(&caller.actor), id, version)
        .await?;
    note("read_link", id, &caller.actor);
    Ok(Link::new(state, link))
}

pub async fn upload_link(
    state: &AppState,
    caller: &Caller,
    id: &str,
    based_on: Option<u32>,
    keep_files: bool,
) -> ApiResult<Link> {
    let opened = open(state, caller, id, Right::Edit).await?;
    let asking = opened.asking(&caller.actor);
    let link = state
        .db
        .upload_link(asking, id, based_on, keep_files)
        .await?;
    note("upload_link", id, &caller.actor);
    Ok(Link::new(state, link))
}

/// Shares with somebody the directory knows. Crews are known only to the service that runs them: it says their name,
/// and people can change the right of a crew that has one.
pub async fn share(
    state: &AppState,
    caller: &Caller,
    id: &str,
    to: Recipient,
    right: Right,
    crew_name: Option<String>,
) -> ApiResult<()> {
    let opened = open(state, caller, id, Right::Edit).await?;
    let unknown = |what: &str| ApiError::from(Error::not_found(what));
    // the ID as the directory writes it: rights are compared letter by letter
    let (to, name, mail) = match to {
        Recipient::Person(person) => {
            let person = member(state, &person).await?;
            (Recipient::Person(person.id), person.name, person.mail)
        }
        Recipient::Group(group) => {
            let group = state.directory.group(&group).await?;
            let group = group.ok_or_else(|| unknown("The group"))?;
            (Recipient::Group(group.id), group.name, None)
        }
        Recipient::Organisation => (to, String::new(), None),
        Recipient::Crew(_) => {
            let known = state.db.principal_name(&to).await?;
            let name = crew_name.filter(|_| caller.is_service).or(known);
            let name = name.ok_or_else(|| unknown("The crew"))?;
            (to, name, None)
        }
    };
    let grant = Grant {
        to,
        name,
        mail,
        right,
    };
    let actor = Actor {
        started_by: starter(state, caller, &opened.artifact, &grant).await?,
        ..caller.actor.clone()
    };
    state.db.share(opened.asking(&actor), id, &grant).await?;
    tracing::info!(
        target: "audit",
        action = "share",
        artifact = id,
        who = caller.actor.holder.kind(),
        id = caller.actor.holder.id(),
        with = grant.to.kind(),
        with_id = grant.to.id(),
        right = right.name(),
    );
    Ok(())
}

/// Who started the crew that shares. When they would have to look after the artifact, only if they can sign in.
async fn starter(
    state: &AppState,
    caller: &Caller,
    artifact: &Artifact,
    grant: &Grant,
) -> ApiResult<Option<Person>> {
    let Some(starter) = &caller.actor.started_by else {
        return Ok(None);
    };
    let names_editor = grant.right == Right::Edit && matches!(grant.to, Recipient::Person(_));
    if !grant.to.is_people() || names_editor || artifact.facts.has_editor() {
        return Ok(Some(starter.clone()));
    }
    let found = state.directory.person(&starter.id).await?;
    let found = found.filter(|person| !person.is_guest);
    Ok(found.map(|person| Person {
        id: person.id,
        name: person.name,
    }))
}

/// Somebody of the organisation.
pub async fn member(state: &AppState, id: &str) -> ApiResult<DirectoryPerson> {
    let person = state.directory.person(id).await?;
    let person = person.ok_or_else(|| Error::not_found("The person"))?;
    if person.is_guest {
        return Err(ApiError::invalid(format!(
            "{} is a guest. Guests cannot use Lighttable.",
            person.name
        )));
    }
    Ok(person)
}

pub async fn unshare(
    state: &AppState,
    caller: &Caller,
    id: &str,
    from: &Recipient,
) -> ApiResult<()> {
    let opened = open(state, caller, id, Right::Edit).await?;
    state
        .db
        .unshare(opened.asking(&caller.actor), id, from)
        .await?;
    tracing::info!(
        target: "audit",
        action = "unshare",
        artifact = id,
        who = caller.actor.holder.kind(),
        id = caller.actor.holder.id(),
        with = from.kind(),
        with_id = from.id(),
    );
    Ok(())
}

pub async fn versions(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Vec<Version>> {
    open(state, caller, id, Right::Edit).await?;
    Ok(state.db.versions(id).await?)
}

/// Returns the number of the new version.
pub async fn restore(
    state: &AppState,
    caller: &Caller,
    id: &str,
    number: u32,
    based_on: u32,
) -> ApiResult<u32> {
    let opened = open(state, caller, id, Right::Edit).await?;
    let new = state
        .db
        .restore(opened.asking(&caller.actor), id, number, based_on)
        .await?;
    note("restore", id, &caller.actor);
    Ok(new)
}

pub async fn delete_version(
    state: &AppState,
    caller: &Caller,
    id: &str,
    number: u32,
) -> ApiResult<()> {
    let opened = open(state, caller, id, Right::Edit).await?;
    let asking = opened.asking(&caller.actor);
    state.db.delete_version(asking, id, number).await?;
    note("delete_version", id, &caller.actor);
    Ok(())
}

/// Whether whoever handed out a link still has the right it needs; `Asking` for the database needs the members.
pub async fn issuer(state: &AppState, link: &lighttable_db::links::Link) -> ApiResult<Opened> {
    let caller = Caller {
        actor: link.issuer.clone(),
        is_admin: false,
        is_member: false,
        is_service: false,
    };
    access::admit(state, &caller, &link.artifact_id, link.needed).await
}

/// People and groups to share with. Guests are left out.
pub async fn find(state: &AppState, text: &str) -> ApiResult<Found> {
    let text = text.trim();
    if text.chars().count() < 2 {
        return Err(ApiError::invalid("Search for at least two characters."));
    }
    let (people, groups) = futures::try_join!(
        state.directory.search_people(text),
        state.directory.search_groups(text)
    )?;
    let people = people.into_iter().filter(|person| !person.is_guest);
    Ok(Found {
        people: people.collect(),
        groups,
    })
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Found {
    pub people: Vec<DirectoryPerson>,
    pub groups: Vec<lighttable_core::directory::DirectoryGroup>,
}

/// Lets a crew use an artifact as the sender can, but at most with this right. Returns the right it got.
pub async fn pass(
    state: &AppState,
    sender: &Caller,
    id: &str,
    to: &lighttable_db::crews::Receiver<'_>,
    wanted: Right,
) -> ApiResult<Right> {
    let opened = open(state, sender, id, Right::Read).await?;
    let right = opened.right.min(wanted);
    let asking: Asking<'_> = opened.asking(&sender.actor);
    state.db.pass(asking, id, to, right).await?;
    note("pass", id, &sender.actor);
    Ok(right)
}
