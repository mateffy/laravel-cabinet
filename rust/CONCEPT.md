# laravel-cabinet: concept

This file explains the design: what the library stores, why, and where its limits are. The
[README](README.md) shows how to use it.

## 1. The core rule

A folder is a path. Code declares the folders that must exist; users and code add the others. No
folder that code declares is ever a database row, so there is nothing to create when a model is
created, and nothing to backfill when a fixed folder is added later.

## 2. Data model

| Table | Holds | Key |
| --- | --- | --- |
| `cabinet_files` | a stored file: disk, path, name, MIME type, size, SHA-256, kind, metadata, made variants | ULID |
| `cabinet_entries` | something in a folder: the folder path, a name, a kind, a source, and one target (`file_id`, `external_id`, or `record_type` + `record_key`), metadata, a position | ULID |
| `cabinet_folders` | dynamic folders only: path, parent, name, optional rules | path |

- An entry points at a stored file, an item of a source, or a model of the app. Several entries can
  point at the same stored file; the file is deleted with its last entry (`CABINET_DELETE_ORPHANS`).
- Paths are at most 512 bytes, so the folder columns fit an index on MySQL, PostgreSQL, and SQLite.
- Model entries use a type name and a key as strings, not the framework's `#[morph]` enums. Those are
  closed sets at compile time, and a library can't know the app's models.

## 3. Folders

| Kind | Source of truth | Editable |
| --- | --- | --- |
| structure | the way to a mount, such as `crm` for `crm/contacts` | no |
| model | `HasFolder::BASE` + the model's key | no |
| fixed | a `Folders` enum, mounted for a model or with `.fixed::<F>(base)` | no |
| dynamic | a row in `cabinet_folders` | yes |

The registry answers what a path is without a query. A listing merges the folders that code
declares (with `list_for_folder` for model folders), the dynamic rows whose parent is the path, and
the entries in it. Adding an entry to a path stores the dynamic folders above it that code doesn't
declare, so the browser can list them.

Rules: a path takes the rules of the nearest fixed folder at or above it. Dynamic folders may store
rules of their own; they narrow the inherited rules and never widen them. Moving a dynamic folder
checks the rules of its new place for everything inside it.

## 4. Variants and transformers

The app's variants are one enum, so URLs and folder rules take values that the compiler checks.
Only the names reach the database and URLs. A transformer either builds a URL (imgproxy,
Cloudflare) or makes the image in the app (`Native`, stored next to the original and recorded in
`cabinet_files.variants`). Native variants are made on the first request, or with
`cabinet:variants`.

## 5. Sources

A source turns a URL into an ID, finds a title and a thumbnail when it can, and gives the preview.
Only the ID and what was found are stored. Embeds come from the source's template, never from user
input. `Link` stores any allowed URI and never fetches it, which keeps the server from being used
to reach internal addresses, and lets apps store IDs such as `spotify:track:…`.

## 6. The HTTP API

The API is closed by default: with routes on and no authorizer, the app doesn't start. Each request
asks the authorizer with an action and a target (folder and entry). Moves and copies ask for both
the source and the destination. Files are served inline only for types that can't run scripts on
the app's origin.

## 7. Checks at boot

The provider refuses to start when a folder uses an unregistered variant or source, when two fixed
folders share a name, when two model types share a base, when a base isn't a valid path, when the
disk isn't configured, or when the API has no authorizer.

## 8. Framework gaps (Laravel Rust 0.2)

- Disks are local, S3, and Laravel Cloud; no custom drivers.
- Visibility is per disk.
- One byte range per request.
- `Deleted` events can't be queued, and bulk deletes skip events: delete a model's files in a
  listener that runs at once, and run `cabinet:clean` for the rest.

## 9. Status

Prototype, December 2026. Tested on SQLite, PostgreSQL, and MySQL. Not yet done: direct uploads to
S3 with `temporary_upload_url`, zip downloads of a selection, `Mount` sources that list a remote
folder (a YouTube channel, an S3 prefix), and per-entry permissions beyond the authorizer.
