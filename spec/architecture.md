# Architecture

Lighttable keeps files and folders for agents and people: with a title, a fixed address, rights and an end. It knows
nothing about what they are for. [README.md](../README.md) covers setup and configuration, [links.md](links.md) what
programs do with links.

## 1. Code

| Path | Holds |
|---|---|
| `rs/crates/lighttable-core` | Domain types, who may do what, terms, paths, text rules, the port to the directory. No I/O. |
| `rs/crates/lighttable-db` | PostgreSQL: migrations (`db/migrations`), typed access, cleaning up |
| `rs/crates/lighttable-store` | The files: Azure Blob Storage, or a directory for development |
| `rs/crates/lighttable-directory` | People and groups: Microsoft Graph, or a file for development; Azure credentials |
| `rs/crates/lighttable-openid` | Signing keys of Entra ID |
| `rs/crates/lighttable-server` | The one binary: HTTP API, links, files for browsers, MCP server, sign-in, web app hosting, worker |
| `ts/app` | Web app (React, Fluent UI, Vite) |
| `ts/libs/api` | API client types, generated from `spec/openapi.json` |
| `ts/e2e` | Tests in Chromium, Firefox and WebKit |

The sign-in of MCP clients, the Azure credentials and `lighttable-openid` began as copies of those in
[Switchboard](https://github.com/coreprocess/switchboard). They are small, and a shared library would tie the releases of
both together. A correction to one belongs in the other, too.

## 2. Data

An **artifact** has **versions**, a version has **files**, a file refers to a **blob**. A blob is one object in the
store, named by its ID. A version is written while its number is missing; completing it gives it the next number and makes
it the current one, in one transaction. Versions never change afterwards. A version that starts from the files of
another refers to the same blobs, and a file whose content the artifact already has is not kept a second time.

**Grants** say who has which right: a person, a group, the organisation, a crew. **Passes** say what a crew was given in
messages, and by whom; a pass gives no more than its giver has at the moment it is used. The **owner** only decides in
whose list an artifact is shown as their own.

What somebody may do follows from the grants, the passes and the directory alone (`Facts::right_of`). The directory is
asked only when its answer can matter, and its answers are kept for five minutes.

**Always a human.** Once an artifact is open to people, a person with *Edit* remains: the last one cannot be removed. When
a crew shares an artifact without naming one, the person who started the crew gets *Edit*. Artifacts whose editors all lost
their account are shown to admins.

**Ends.** What only crews can open ends after hours, what people can open after days. The first person or group that gets a
right moves the end to the longer term. Replacing the files begins the term again. Every end is a time that is written down when it is set, so
other terms change none of them. When a crew is deleted, what only it
could open is deleted, too. A deleted artifact leaves a row that lets its address say so, without a title.

## 3. Ways in

| Way | Who acts |
|---|---|
| Web app and API with a token of a person | The person |
| API with the app role `Lighttable.Service` and the header `lighttable-acting` | The person or crew the service names |
| MCP server | The person who signed in for the client, never as an admin |
| `/l/<token>` | Whoever made the link |
| `/content/<token>` | The person who opened the page |

All of them end at the same functions (`actions.rs`), which check the right and write the audit log.

A **link** is a random token whose hash is in the database, with the artifact, the version and the issuer. The address of
**content** carries its meaning itself, encrypted: it is asked for by every picture of a report, and has to be valid for
all files of a folder. For both, the right is checked on every request.

**Uploads** stream through a pod into the store in pieces, with the checksum made on the way. A pod takes 16 at a time;
others wait for their turn, and get `503` with `Retry-After` when it does not come; the web app then sends the file again.
Completing compares the number and size of the files with what the program says it sent.

**Replacing** names the version it is based on. When another one became current meanwhile, completing is refused, and the
answer says so; nothing is overwritten unseen.

## 4. Reports in the browser

A report is HTML that an agent wrote after reading anything at all. So it is treated as hostile:

- It is shown in a frame with `sandbox="allow-scripts"`, and the same sandbox is set by the policy of the answer. The frame
  has an origin of its own that is equal to no other: no cookies, no storage, no access to the page around it.
- The policy allows files below `/content/<token>/files/` and what is written into the page. No other host, no form.
- The policy of the web app allows frames only from itself, so the frame cannot be led to another host.
- A small script that Lighttable puts first (`hook.js`) reports clicks on links that lead out. The web app shows the target
  and opens it when the person agrees. It saves a file of the artifact only right after a click, and asks when that click
  may have been one in the web app. The script is a convenience; the isolation does not depend on it, except for the
  removal of WebRTC, which no policy covers. So scripts run only in HTML that has a place for it: not in XML or SVG.
- `Sec-Fetch-Dest` tells whether an answer goes into a frame. A page that would fill a tab is saved instead, and so is one
  for which the browser says nothing.
- PDF files are shown by the browser's own viewer, which does not start in a sandbox. They get a policy without scripts.

## 5. Cleaning up

Each pod looks every minute; an advisory lock lets one of them look at a time. Rows of ended artifacts, versions and links go
first. Then blobs nothing refers to are marked, deleted in the store, and forgotten when the store confirmed it. A blob
has its row before the upload begins, so an upload that was cut off is found as well.

The same worker asks the directory once a day whether the people it knows still exist.
