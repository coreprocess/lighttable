//! The tools of the MCP server.

use lighttable_core::{
    access::{Grant, Pass, Recipient, Right},
    artifact::File,
};
use lighttable_db::artifacts::{New, View};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{
    AppState, actions,
    error::{ApiError, ApiResult, ErrorKind},
    identity::Caller,
    routes::artifacts::page,
    shape::{Details, Summary},
};

const HOURS_PER_DAY: u32 = 24;
/// More files than this are only counted; a read link lists them all.
const MAX_FILES_SHOWN: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    ListArtifacts,
    GetArtifact,
    UploadArtifact,
    DownloadArtifact,
    FindRecipients,
    ShareArtifact,
    ExtendArtifact,
    DeleteArtifact,
}

struct Definition {
    tool: Tool,
    name: &'static str,
    description: &'static str,
    /// The properties of the input and which of them are required.
    input: fn() -> (Value, &'static [&'static str]),
    is_read_only: bool,
    is_destructive: bool,
}

const ID: &str = "The artifact's ID (art_…) or its address.";

const TOOLS: [Definition; 8] = [
    Definition {
        tool: Tool::ListArtifacts,
        name: "list_artifacts",
        description: "Lists the artifacts your user can open, the ones changed last first.",
        input: || {
            let views = json!(["all", "mine", "shared"]);
            let input = json!({
                "view": {"type": "string", "enum": views, "description": "mine: your user's own. shared: those of \
                    others. all when absent."},
                "title": {"type": "string", "description": "Part of the title."},
                "after": {"type": "string", "description": "'next' of the page before."},
            });
            (input, &[])
        },
        is_read_only: true,
        is_destructive: false,
    },
    Definition {
        tool: Tool::GetArtifact,
        name: "get_artifact",
        description: "Shows an artifact: its title, files, end, and who can open it.",
        input: || {
            (
                json!({"artifact": {"type": "string", "description": ID}}),
                &["artifact"],
            )
        },
        is_read_only: true,
        is_destructive: false,
    },
    Definition {
        tool: Tool::UploadArtifact,
        name: "upload_artifact",
        description: "Creates an artifact, or replaces the files of one, and returns a link to upload to. Upload every \
            file with curl, then complete the upload; nothing is visible before. Only your user can open a new \
            artifact until it is shared. If an HTML report has several files, name its first page index.html and load \
            the others by relative paths: it can load nothing from elsewhere.",
        input: || {
            let input = json!({
                "title": {"type": "string", "description": "For a new artifact."},
                "artifact": {"type": "string", "description": format!("To replace its files: {ID}")},
                "based_on": {"type": "integer", "description": "The version you worked from, from get_artifact; \
                    required to replace files. The upload is refused if somebody replaced it meanwhile."},
                "keep_files": {"type": "boolean", "description": "Start with the files of the current version instead \
                    of none."},
                "keep_days": {"type": "integer", "description": "How long a new artifact stays. As long as possible \
                    when absent."},
            });
            (input, &[])
        },
        is_read_only: false,
        is_destructive: false,
    },
    Definition {
        tool: Tool::DownloadArtifact,
        name: "download_artifact",
        description: "Returns a link that curl reads the files of an artifact from.",
        input: || {
            let input = json!({
                "artifact": {"type": "string", "description": ID},
                "version": {"type": "integer", "description": "The current one when absent."},
            });
            (input, &["artifact"])
        },
        is_read_only: true,
        is_destructive: false,
    },
    Definition {
        tool: Tool::FindRecipients,
        name: "find_recipients",
        description: "Finds people of the organisation by name or mail address, and groups by name, to share with.",
        input: || {
            let search = json!({"type": "string", "description": "At least two characters."});
            (json!({"search": search}), &["search"])
        },
        is_read_only: true,
        is_destructive: false,
    },
    Definition {
        tool: Tool::ShareArtifact,
        name: "share_artifact",
        description: "Lets others open an artifact, changes what they may do, or takes their right away. Share only \
            with whom your user named.",
        input: || {
            let input = json!({
                "artifact": {"type": "string", "description": ID},
                "with": {"type": "string", "enum": ["person", "group", "organisation"]},
                "id": {"type": "string", "description": "Of the person or group, from find_recipients."},
                "right": {"type": "string", "enum": ["read", "edit", "none"], "description": "edit includes \
                    replacing, sharing and deleting. The organisation can only read. none takes the right away."},
            });
            (input, &["artifact", "with", "right"])
        },
        is_read_only: false,
        is_destructive: false,
    },
    Definition {
        tool: Tool::ExtendArtifact,
        name: "extend_artifact",
        description: "Moves the end of an artifact.",
        input: || {
            let input = json!({
                "artifact": {"type": "string", "description": ID},
                "days": {"type": "integer", "description": "From now on. As long as possible when absent."},
            });
            (input, &["artifact"])
        },
        is_read_only: false,
        is_destructive: false,
    },
    Definition {
        tool: Tool::DeleteArtifact,
        name: "delete_artifact",
        description: "Deletes an artifact with all its versions, for everyone and for good.",
        input: || {
            (
                json!({"artifact": {"type": "string", "description": ID}}),
                &["artifact"],
            )
        },
        is_read_only: false,
        is_destructive: true,
    },
];

pub fn definitions() -> Vec<Value> {
    let definitions = TOOLS.iter().map(|definition| {
        let (properties, required) = (definition.input)();
        json!({
            "name": definition.name,
            "description": definition.description,
            "inputSchema": {
                "type": "object", "properties": properties, "required": required, "additionalProperties": false,
            },
            "annotations": {
                "readOnlyHint": definition.is_read_only, "destructiveHint": definition.is_destructive,
                "openWorldHint": false,
            },
        })
    });
    definitions.collect()
}

pub fn find(name: &str) -> Option<Tool> {
    let found = TOOLS.iter().find(|definition| definition.name == name);
    found.map(|definition| definition.tool)
}

fn read<T: DeserializeOwned>(arguments: Value) -> ApiResult<T> {
    serde_json::from_value(arguments).map_err(|error| ApiError::invalid(error.to_string()))
}

/// Facts for the client. People and agents wrote some of these texts; inside JSON they cannot pass for anything else.
fn pretty(value: &Value) -> Vec<String> {
    vec![format!("{value:#}")]
}

pub async fn call(
    state: &AppState,
    caller: &Caller,
    tool: Tool,
    arguments: Value,
) -> ApiResult<Vec<String>> {
    match tool {
        Tool::ListArtifacts => list(state, caller, read(arguments)?).await,
        Tool::GetArtifact => {
            let One { artifact } = read(arguments)?;
            let id = id_of(state, &artifact);
            let details = actions::details(state, caller, &id).await?;
            Ok(pretty(&details_of(&details)))
        }
        Tool::UploadArtifact => upload(state, caller, read(arguments)?).await,
        Tool::DownloadArtifact => download(state, caller, read(arguments)?).await,
        Tool::FindRecipients => {
            let Search { search } = read(arguments)?;
            let found = actions::find(state, &search).await?;
            Ok(pretty(
                &json!({"people": found.people, "groups": found.groups}),
            ))
        }
        Tool::ShareArtifact => share(state, caller, read(arguments)?).await,
        Tool::ExtendArtifact => {
            let Extend { artifact, days } = read(arguments)?;
            let id = id_of(state, &artifact);
            let hours = days.map(|days| days.saturating_mul(HOURS_PER_DAY));
            let end = actions::extend(state, caller, &id, hours).await?;
            Ok(pretty(&json!({"id": id, "expires_at": end})))
        }
        Tool::DeleteArtifact => {
            let One { artifact } = read(arguments)?;
            let id = id_of(state, &artifact);
            actions::delete(state, caller, &id).await?;
            Ok(pretty(&json!({"id": id, "deleted": true})))
        }
    }
}

/// The ID in an address of this installation; anything else is taken as an ID.
fn id_of(state: &AppState, text: &str) -> String {
    let start = state.config.artifact_address("");
    let rest = text.trim().strip_prefix(&start);
    let id = rest.map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default());
    id.unwrap_or_else(|| text.trim()).to_owned()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    artifact: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    search: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Extend {
    artifact: String,
    days: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    view: Option<String>,
    #[serde(default)]
    title: String,
    after: Option<String>,
}

async fn list(state: &AppState, caller: &Caller, input: List) -> ApiResult<Vec<String>> {
    let view = match input.view.as_deref() {
        None | Some("all") => View::All,
        Some("mine") => View::Mine,
        Some("shared") => View::Shared,
        Some(_) => return Err(ApiError::invalid("view: all, mine or shared")),
    };
    let page = page(&input.title, input.after.as_deref(), None)?;
    let found = actions::list(state, caller, view, page).await?;
    let artifacts: Vec<Value> = found.summaries.iter().map(summary_of).collect();
    let mut facts = json!({"artifacts": artifacts});
    if let Some(next) = found.next {
        facts["next"] = next.to_string().into();
    }
    if found.is_incomplete {
        facts["note"] = "The directory of the organisation did not answer. What was shared with a group of your user \
            can be missing."
            .into();
    }
    Ok(pretty(&facts))
}

fn summary_of(artifact: &Summary) -> Value {
    json!({
        "id": artifact.id, "title": artifact.title, "address": artifact.address,
        "your_users_right": artifact.right, "created_by": artifact.creator.name,
        "changed_at": artifact.changed_at, "expires_at": artifact.expires_at,
        "version": artifact.current.as_ref().map(|version| version.number),
        "files": artifact.current.as_ref().map(|version| version.files),
        "bytes": artifact.current.as_ref().map(|version| version.bytes),
    })
}

fn details_of(details: &Details) -> Value {
    let mut facts = summary_of(&details.summary);
    let recipient = |grant: &Grant| {
        let mut entry = json!({"kind": grant.to.kind(), "right": grant.right});
        if grant.to != Recipient::Organisation {
            entry["id"] = grant.to.id().into();
            entry["name"] = grant.name.as_str().into();
        }
        entry
    };
    let grants = details.summary.grants.iter().map(recipient);
    facts["shared_with"] = grants.collect::<Vec<_>>().into();
    let file = |file: &File| json!({"path": file.path, "bytes": file.size});
    let files = details.files.iter().take(MAX_FILES_SHOWN).map(file);
    facts["file_list"] = files.collect::<Vec<_>>().into();
    if details.files.len() > MAX_FILES_SHOWN {
        let note = format!(
            "file_list has only the first {MAX_FILES_SHOWN} files; the manifest of download_artifact has all."
        );
        facts["note"] = note.into();
    }
    let pass = |pass: &Pass| json!({"crew": pass.crew_name, "right": pass.right, "given_by": pass.from_name});
    let passes = details.summary.passes.iter().map(pass);
    if details.summary.right == Right::Edit {
        facts["given_to_crews_in_messages"] = passes.collect::<Vec<_>>().into();
    }
    facts
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    title: Option<String>,
    artifact: Option<String>,
    based_on: Option<u32>,
    #[serde(default)]
    keep_files: bool,
    keep_days: Option<u32>,
}

async fn upload(state: &AppState, caller: &Caller, input: Upload) -> ApiResult<Vec<String>> {
    let id = match (&input.artifact, &input.title) {
        (Some(artifact), None) if input.keep_days.is_none() => id_of(state, artifact),
        (None, Some(title)) if input.based_on.is_none() && !input.keep_files => {
            let new = New {
                title,
                keep_hours: input
                    .keep_days
                    .map(|days| days.saturating_mul(HOURS_PER_DAY)),
                key: None,
            };
            actions::create(state, caller, new).await?.id
        }
        _ => {
            return Err(ApiError::invalid(
                "Name either a title and perhaps keep_days for a new artifact, or the artifact to replace with \
                 based_on and perhaps keep_files.",
            ));
        }
    };
    let link = actions::upload_link(state, caller, &id, input.based_on, input.keep_files).await?;
    let url = &link.url;
    // whoever only adds files does not know how many there are together
    let body = if input.keep_files {
        ""
    } else {
        " --json '{\"files\": <count>, \"bytes\": <sum of sizes>}'"
    };
    let facts = json!({
        "id": id, "address": state.config.artifact_address(&id), "upload_link": url,
        "link_expires_at": link.expires_at, "replaces_version": link.version,
        "how": [
            format!("For every file: curl -fsS -T <file> '{url}/files/<path in the artifact, percent-encoded>'"),
            format!("At the end: curl -fsS -X POST{body} '{url}/complete'"),
        ],
        "note": "The link is a secret: it works for an hour without a sign-in. Give people the address instead.",
    });
    Ok(pretty(&facts))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Download {
    artifact: String,
    version: Option<u32>,
}

async fn download(state: &AppState, caller: &Caller, input: Download) -> ApiResult<Vec<String>> {
    let id = id_of(state, &input.artifact);
    let link = actions::read_link(state, caller, &id, input.version).await?;
    let url = &link.url;
    let facts = json!({
        "id": id, "version": link.version, "read_link": url, "link_expires_at": link.expires_at,
        "how": [
            format!("The list of files: curl -fsS '{url}/manifest.json'"),
            format!("One file: curl -fsS -o <file> '{url}/files/<path, percent-encoded>'"),
        ],
        "note": "The link is a secret: it works for an hour without a sign-in. Give people the address instead.",
    });
    Ok(pretty(&facts))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Share {
    artifact: String,
    with: String,
    #[serde(default)]
    id: String,
    right: String,
}

async fn share(state: &AppState, caller: &Caller, input: Share) -> ApiResult<Vec<String>> {
    let id = id_of(state, &input.artifact);
    let to = Recipient::from_parts(&input.with, &input.id)
        .filter(Recipient::is_people)
        .ok_or_else(|| {
            ApiError::invalid(
                "with: person or group, with an id from find_recipients, or organisation",
            )
        })?;
    match (input.right.as_str(), Right::from_name(&input.right)) {
        (_, Some(right)) => actions::share(state, caller, &id, to, right, None).await?,
        ("none", None) => actions::unshare(state, caller, &id, &to).await?,
        _ => return Err(ApiError::invalid("right: read, edit or none")),
    }
    let facts = match actions::details(state, caller, &id).await {
        Ok(details) => details_of(&details),
        Err(error) if error.kind() == ErrorKind::PermissionError => {
            json!({"id": id, "done": true, "note": "Your user can no longer open it."})
        }
        Err(_) => json!({"id": id, "done": true, "note": "Who can open it now could not be read."}),
    };
    Ok(pretty(&facts))
}
