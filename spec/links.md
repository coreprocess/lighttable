# Links for programs

A link lets a program read or write one artifact without signing in. Whoever hands it out decides what it opens:
the link works as long as that person or crew has the right itself, and for one hour at most.

A link is an address without a trailing slash, `https://lighttable.example.com/l/<token>`. The token is a secret.
Programs keep it out of their logs, follow no redirects, and only use links whose origin they were configured with.

Paths of files are relative, use `/`, and have no empty, `.` or `..` segments. In an address each segment is
percent-encoded.

## Read link

| Request | Answer |
|---|---|
| `GET <link>/manifest.json` | what the artifact holds, see below |
| `GET <link>/files/<path>` | the file; one `Range` is supported |

```json
{
  "id": "art_…",
  "title": "Post in November",
  "version": 3,
  "start_path": "index.html",
  "expires_at": "2026-12-24T11:00:00Z",
  "files": [
    { "path": "index.html", "size": 5120, "media_type": "text/html", "sha256": "…" }
  ]
}
```

`expires_at` is the end of the link. `start_path` is absent when nothing is to be shown first. A read link without a
version of its own shows the version that was current when it was made, so all files belong together.

## Upload link

An upload link fills one new version. Nobody sees it before it is complete.

| Request | Answer |
|---|---|
| `PUT <link>/files/<path>` | `201` with `path`, `size`, `media_type` and `sha256`; a second `PUT` replaces the file |
| `DELETE <link>/files/<path>` | `204`, also when there is no such file |
| `GET <link>/manifest.json` | what was uploaded so far, plus `keep_files`, `digest`, and `limits`: `file_bytes`, `artifact_bytes`, `files` |
| `POST <link>/complete` | `200` with `id`, `title`, `version`, `address`, `files` (count) and `bytes` |

The body of `PUT` is the file as it is, so `curl -fsS -T report.pdf <link>/files/` works: curl appends the name.

`complete` takes JSON with `files` and `bytes`: how many files the new version holds and their size together. A link can
begin with the files of the version before; they count, too, the manifest lists them and says `keep_files: true`. A third
field, `digest`, is the one of the manifest: it stands for the paths and checksums listed there. A program that compared
the manifest with its own files passes it on, so that nothing another program sends through the same link in between gets
into the version. Each field may be left out. If one does not match what is there, the answer is `409` and nothing
changes. A second `complete` gets the same answer as the first. After it, `PUT` and `DELETE` are answered with `409`.

Whoever hands out a link to replace files says which version they worked from. If another one is current when the upload
is completed, the answer is `409` and names it.

The manifest names path, size and `sha256` of every file of the new version, but no `version`. It stays readable after
`complete` until the link ends. A program that was interrupted compares it with its own files and sends only what is
missing.

## Errors

Every answer that is not a success is JSON:

```json
{ "error": { "type": "invalid_request_error", "message": "The file is larger than 500 MB." } }
```

| Status | Meaning | Try again? |
|---|---|---|
| `400` | the request is wrong; the message says how | no |
| `403` | whoever handed out the link has lost the right | no |
| `404` | the link is unknown or has expired, or the file does not exist | no |
| `405` | the address does not take this method | no |
| `409` | the version is complete already, does not hold what `complete` says, or is based on one that was replaced | no |
| `413` | a limit is exceeded | no |
| `416` | the file has no such range | no |
| `429`, `5xx` | not available now, or the upload was interrupted | yes, after a pause; `Retry-After` can say how long |

The message is written for the agent that handed out the link; pass it on.

A file that is refused is still read to its end, for up to 30 seconds, so that the answer also arrives through a proxy
that sends the whole file first. A program that sends `Expect: 100-continue`, as curl does for large files, gets the
answer before it sends the file.
