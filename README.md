# Lighttable

Lighttable is a self-hosted place for what agents and people make: reports, tables, images, documents, whole folders. Everything gets a title, a fixed address, rights and an end. Agents put things there and take things from there without the content passing through a model; people open them in the browser, share them, and see what replaced what.

- **People** use the web app, on a computer or a phone, in English or German.
- **Agent platforms** act for their crews of agents over the API, with an app role of their own.
- **Local agents** such as Claude Code work in their person's name, over the Model Context Protocol (MCP).
- **Other programs** get a link that reads or fills one artifact for an hour. [spec/links.md](spec/links.md) describes it.

Files are kept in Azure Blob Storage, everything else in PostgreSQL. People sign in with Microsoft Entra ID.

## Concepts

| Term | Meaning |
|---|---|
| **Artifact** | A file or a folder of files, with a title and the address `https://<host>/a/<id>`. The address never changes, and it opens nothing by itself. |
| **Version** | What an artifact held at a time. Replacing its files makes a new version; nobody sees it before the upload is complete. Whoever may edit can look at old versions and bring one back. |
| **Right** | *Read*, or *Edit*: replace, share, extend and delete. Somebody who shared an artifact cannot be locked out by accident: a person with *Edit* always remains. |
| **Recipient** | Who has a right: a person, a group of Entra ID (also a team), everyone in the organisation, or a crew of agents. The organisation can only read. Guests of the tenant cannot use Lighttable. |
| **Crew** | Agents that work together on an agent platform. The platform says for which crew it acts. |
| **End** | When an artifact is deleted, for good. What only a crew can open stays 24 hours, what people can open 90 days; replacing the files starts the term again. Whoever may edit extends it, by 90 days from today at most. Old versions stay 30 days. Admins change these terms; ends that are set already stay. |

**Addresses in messages.** An agent platform tells Lighttable which addresses were in a message to a crew. The crew may then open these artifacts as long as the sender may. The address with `/edit` at its end passes on *Edit*, if the sender has it.

**What a report may do.** A page is shown in a frame that has no access to Lighttable, to the person's sign-in or to the network. It can load the files of its own artifact and nothing else. A link that leads out shows its target first and asks. So a report brings everything it needs: name its first page `index.html` and load the rest by relative paths.

**Admins** (app role `Lighttable.Admin`) see title, size, recipients and end of all artifacts, not their contents. They can hand an artifact to another person, delete it, and change the terms. They can take over an artifact themselves only when people could open it and no person with an account and no group may edit it any more.

## Setup

You need a PostgreSQL database (17), an Azure storage account, a place to run the container (such as AKS with workload identity) and an Entra tenant where you can create app registrations.

### 1. Identity of the pods

Create a user-assigned managed identity, or an app registration without a secret, with a federated credential for the pods' service account. On AKS, the service account annotation and the pod label provide the variables it needs (`AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_FEDERATED_TOKEN_FILE`).

| Role or permission | On | For |
|---|---|---|
| Storage Blob Data Contributor | the blob container | the files |
| `User.ReadBasic.All` (application) | Microsoft Graph | finding people to share with |
| `GroupMember.Read.All` (application) | Microsoft Graph | finding groups, and who belongs to one |

The two permissions of Microsoft Graph need the consent of an administrator of the tenant.

### 2. Storage

Create a private container for Lighttable alone and set its address as `BLOB_STORE`. Lighttable deletes what has ended; soft delete and versioning of the storage account keep it longer, which can be wanted.

### 3. Sign-in

Create an app registration for the web app and the API:

- a single-page application with the redirect URI `https://<host>/`;
- the application ID URI `api://<client id>` and the scope `access`, which users may consent to;
- access tokens of version 2 (`requestedAccessTokenVersion: 2`);
- the optional claim `acct` in access tokens and ID tokens. Lighttable tells guests by it and refuses sign-ins without it;
- the app role `Lighttable.Admin` for users, and `Lighttable.Service` for applications.

Give `Lighttable.Service` only to the identity of your agent platform: Lighttable believes it when it says for which person or crew it acts.

Set `ENTRA_TENANT_ID` and `ENTRA_CLIENT_ID`. For [local agents](#local-agents-mcp), Lighttable signs people in itself, through the same app registration. Add to it:

- the platform **Web** with the redirect URI `https://<host>/oauth/mcp/callback`;
- a federated credential for the pods' service account (issuer: the cluster's OIDC issuer, subject `system:serviceaccount:<namespace>:<service account>`, audience `api://AzureADTokenExchange`). It takes the place of a client secret;
- consent to the delegated Microsoft Graph permissions `openid`, `profile` and `offline_access`, if people may not consent themselves.

Without `AZURE_FEDERATED_TOKEN_FILE` in the pod, the MCP server is off, and the log says so at the start.

### 4. Run it

[examples/kubernetes/lighttable.yaml](examples/kubernetes/lighttable.yaml) has a service account, configuration, a deployment with two replicas, a disruption budget, a service and an ingress. Lighttable migrates its database on start.

## Configuration

| Variable | Required | Description |
|---|---|---|
| `PUBLIC_URL` | yes | Where people and programs reach the installation: a host of its own without a path, HTTPS except on `localhost`. Addresses of artifacts begin with it, so keep it |
| `LISTEN` | no | Address and port, default `127.0.0.1:8080`; the image sets `0.0.0.0:8080` |
| `DATABASE_URL` | yes, secret | PostgreSQL connection; for a database outside the cluster add `?sslmode=verify-full`, which checks the server's certificate against the system's CA certificates (`SSL_CERT_FILE` names others) |
| `MASTER_KEY` | yes, secret | 32 random bytes in Base64 (`openssl rand -base64 32`); encrypts the sign-ins of MCP clients and the addresses of files in the browser |
| `BLOB_STORE` | yes | `https://<account>.blob.core.windows.net/<container>`, or `file:///<directory>` for development |
| `ENTRA_TENANT_ID`, `ENTRA_CLIENT_ID` | yes | The app registration of the web app and the API |
| `SIGN_IN` | no | `open`: nobody signs in, and everyone can be anybody. Refused unless `LISTEN` is a loopback address |
| `DIRECTORY_FILE` | no | With `SIGN_IN=open`: the people and groups, as in [dev/people.json](dev/people.json) |
| `MAX_FILE_MB` | no | Default `500`: size of one file |
| `MAX_ARTIFACT_MB` | no | Default `2000`: size of one version |
| `MAX_FILES` | no | Default `5000`: files of one version |
| `LOG_LEVEL` | no | A [tracing filter](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html), default `info` |
| `WEB_DIR` | no | Directory of the built web app; set by the image |
| `LIGHTTABLE_VERSION` | no | The version that logs and MCP clients are told; set by the image |

## Local agents (MCP)

People connect their local agent to `https://<host>/mcp`; the page **Connect** of the web app shows how. In Claude Code:

```sh
claude mcp add --transport http lighttable https://<host>/mcp
claude mcp login lighttable
```

Other clients work if they register themselves (OAuth dynamic client registration) and receive the sign-in's result on the same computer (`http://localhost`, `127.0.0.1` or `[::1]`).

| Tool | Does |
|---|---|
| `list_artifacts` | Lists the artifacts the person can open |
| `get_artifact` | Shows title, files, end, and who can open it |
| `upload_artifact` | Creates an artifact, or replaces the files of one, and returns a link to upload to |
| `download_artifact` | Returns a link to read the files from |
| `find_recipients` | Finds people and groups to share with |
| `share_artifact` | Gives a right, changes it, or takes it away |
| `extend_artifact` | Moves the end |
| `delete_artifact` | Deletes an artifact |

The agent moves the files with `curl`; they don't pass through its context. It has its person's rights, but an admin's agent is no admin.

## HTTP API

[spec/openapi.json](spec/openapi.json) describes it; `lighttable openapi` prints it. Beside it there are:

| Path | Who | Purpose |
|---|---|---|
| `/a/{id}` | everyone who signs in | The page of an artifact |
| `/l/{token}/…` | whoever has the link | [Links for programs](spec/links.md) |
| `/content/{token}/…` | whoever has the address | The files an open page shows. The address names a person, whose right is checked for every file, and ends after eight hours |
| `/mcp` | people, with a token of `/oauth/mcp` | MCP server for local agents |
| `/oauth/mcp/register`, `/authorize`, `/callback`, `/token`, `/.well-known/oauth-*` | everyone; a token needs a sign-in | Sign-in of MCP clients |
| `/healthz`, `/readyz` | everyone | Liveness; readiness (the database answers) |

## Operations

- **Several pods.** Run at least two with rolling updates. PostgreSQL is the only shared state. A pod that is stopped goes on with its uploads for up to 20 seconds.
- **In front of it.** A proxy must pass bodies of `MAX_FILE_MB` under `/l/` without buffering them, and allow requests that take minutes. It should not log the paths under `/l/`, `/content/` and `/oauth/`: they carry tokens.
- **Backup.** Back up the database, and the container if you need to restore files. The two belong together: a database without its files shows artifacts that cannot be opened. After a change of `MASTER_KEY` pages that are open have to be loaded again, and MCP clients sign in again; nothing else is lost.
- **Deleting.** Each pod looks every minute for what has ended. First it is gone for everyone, then from the storage. An address of a deleted artifact says for a year that it has ended.
- **People who leave.** Lighttable asks Microsoft Graph once a day whether people still have an account. An artifact whose editors have all left is listed for admins, who hand it to somebody. An account that is only blocked cannot be told from an active one with these permissions; it cannot sign in either way.
- **Groups.** Who belongs to a group is remembered for five minutes. When Microsoft Graph does not answer, rights that were given to a person by name still work; lists say that something can be missing.
- **Audit log.** Log lines with the target `audit` say who created, opened, uploaded, downloaded, shared, extended, handed over or deleted what. They hold IDs and the reasons admins gave, never titles or contents.

## Security notes

- **An address opens nothing.** Whoever follows it signs in and needs a right. Somebody without one learns whom to ask, and not what the artifact is called.
- **Links for programs** are secrets: one artifact, one direction, one hour. Whoever made the link must still have the right each time it is used. The database holds only a hash of the token.
- **Reports are not trusted.** They run in a sandboxed frame without an origin, under a policy that lets them load the files of their own artifact alone. Opened outside this frame, a page is saved instead of shown; that also holds for browsers from before 2023, which do not say what they load a page for. A report cannot offer a file it makes itself for saving; it can link to files of the artifact, which are saved only after a click. PDF files are shown by the browser's own viewer, which decides what a link in them does.
- **What remains.** Browsers have no policy against connections between browsers (WebRTC). Lighttable removes these interfaces before a report starts, which a determined report might get around. Whoever must rule that out blocks WebRTC in the browsers.
- **Programs that act for others.** The role `Lighttable.Service` can act for every person and crew. Protect that identity like Lighttable itself.
- **MCP servers and other services** that read or fill artifacts get links and no identity. They should only accept links of the hosts they are configured with, and follow no redirects.
- **Logs** contain IDs, sizes and outcomes, not content, titles or tokens.

## Development

[toolchain.env](toolchain.env) names the versions. You need Docker, Rust and Node.js with pnpm.

```bash
docker compose -f dev/compose.yaml up -d --wait   # PostgreSQL and a blob storage for the tests
(cd ts && pnpm install && pnpm build)             # the web app
dev/server.sh                                     # the server on http://localhost:8080
(cd ts && pnpm dev)                               # the web app with live reload
```

The server for development knows the people of [dev/people.json](dev/people.json); the web app lets you choose who you are. Its MCP server takes the same tokens (`dev:<person>`) and offers no sign-in.

Checks before a commit:

```bash
(cd rs && cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace)
(cd ts && pnpm lint && pnpm typecheck && pnpm test)
```

`pnpm e2e` in `ts/` runs the tests in Chromium, Firefox and WebKit against a server in open mode that serves the built web app; `WEB_URL` names its address. [spec/architecture.md](spec/architecture.md) explains the parts and the decisions behind them.

## License

[MIT](LICENSE)
