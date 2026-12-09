# laravel-cabinet: concept

This document explains the design of the Rust crate: what it stores, why it stores it that way,
and where the limits are. The [README](README.md) shows how to use the crate.
[`spec/SPEC.md`](../spec/SPEC.md) is the contract with the PHP package `mateffy/laravel-cabinet`,
which uses the same tables, the same disk layout, and the same HTTP API.

## 1. The core rule

A folder is a path. Code declares the folders that must exist. Users and code add the other
folders at run time. A folder from code holds no database row, so there is nothing to create when
a model is made, and nothing to backfill when a fixed folder is added later.

An entry has exactly one home folder. A reference points to an entry and holds no bytes.

## 2. The data model

The crate uses five tables. The names are fixed, with no prefix. The PHP package uses the same
tables.

| Table | Holds | Key |
| --- | --- | --- |
| `cabinet_meta` | `schema_version` | `key` |
| `cabinet_folders` | user folders only: path, parent, name, optional rules | `path` |
| `cabinet_entries` | one entry: its home folder, name, kind, source, position, file columns, remote columns, record columns, metadata | ULID |
| `cabinet_references` | one use of one entry by one model, in a role, at a position | ULID |
| `cabinet_connections` | one account of one connector: mount, config, credentials, rules, policy, state, cursor | ULID |

- **An entry owns its bytes.** No two entries have the same path on the same disk. Deleting an
  entry deletes its original and its variants. Version 0.1 had a `cabinet_files` table and a
  `CABINET_DELETE_ORPHANS` key. Version 0.2 removes the two: a file without an entry no longer
  exists, so no counter and no orphan clean-up are necessary.
- **A reference holds no bytes.** Many references can point to one entry, and the entry stays in
  its home folder. A model type and a key identify the model, and a role and a position say where
  the model uses the entry.
- **A role is a named use of entries,** such as `cover` or `gallery`. A role holds one entry or an
  ordered list, has rules, and says what deleting an entry does.
- **IDs are lowercase ULIDs** in `string(26)` columns. The two packages make them the same way, and
  a ULID sorts by time.
- **Times are integers**, Unix seconds in UTC. PHP and Rust store dates in different text formats
  and precisions, so integer columns avoid the difference.
- **Who is who is a string.** A record uses `record_type` and `record_key`, and a reference uses
  `model_type` and `model_key`. The model type is a fixed string that the app chooses, such as
  `listing`. A Rust enum cannot serve here: a library cannot know the app's model types at compile
  time, and the two packages must agree on one string for the same model.
- **Flags live in JSON.** The tables use no boolean columns, so a new flag needs no migration.
- **JSON is stored without escaped slashes and without escaped Unicode.** Readers accept any valid
  JSON. `cabinet_entries.metadata` is never null: it holds at least `{}`.

Indexes follow the specification: `(folder, position)` for a listing, `(source, external_id)` and a
unique `(connection_id, external_id)` for a remote file, `(record_type, record_key)` for a record,
and `(sync_state)` for the sync. The unique index makes one entry for one remote file.

## 3. Folder paths and folder kinds

A folder path is a string with `/` between the segments. The root is the empty string. A segment
has 1 to 255 bytes of UTF-8, and it cannot be `.` or `..`, cannot contain `/`, `\`, NUL, or a
control character, and cannot start or end with a space. A path has at most 512 bytes. Paths are
case-sensitive and are not normalized. A segment that starts with `@` is reserved for feeds.

Paths are case-sensitive because the collations of MySQL, PostgreSQL, and SQLite differ. Prefix
queries use `substr(column, 1, n) = prefix`, never `LIKE`: `LIKE` ignores case on SQLite and MySQL,
and `_` in a path is a wildcard. The crate sets `utf8mb4_bin` on MySQL so that `Images` and
`images` are two folders.

| Kind | Source of truth | Stored | Users can rename, move, delete |
| --- | --- | --- | --- |
| Structure | a parent of a declared path, such as `crm` for `crm/contacts` | no | no |
| Model | `HasFolder::BASE` and the model key | no | no |
| Fixed | a `Folders` enum, mounted for a model or with `.fixed::<F>(base)` | no | no |
| User | a row in `cabinet_folders` | yes | yes |
| Mount | a connection's `mount` | the connection | no |
| Feed | a virtual folder of a mount, such as `connections/teams/@recent` | no | no |

The JSON value `dynamic` stays for compatibility. This document calls these folders "user folders".

The registry answers what a path is without a query. A listing merges the folders that code
declares, the stored user folders whose parent is the path, the mounts below it, the feeds of a
mount, and the entries in it. Adding an entry to a path stores the user folders above it that code
does not declare, so the browser can open them later.

## 4. Rules

```json
{ "accepts": ["image"], "sources": [], "max_bytes": null, "single": false, "variants": ["thumb"] }
```

A path takes the rules of the nearest fixed folder at or above it. Each user folder below that
fixed folder narrows the rules in path order:

- `accepts` and `sources`: the common items when the two lists are not empty, else the list that
  is not empty. An empty result would read as "all", so a user folder with no common item keeps
  the outer list.
- `max_bytes`: the smaller value.
- `single`: `true` when one of the two is `true`.
- `variants`: the value of the parent. A user folder cannot add variants.

A user folder can thus make the rules stricter, but never weaker. A mount has the rules of its
connection, or no rules.

The check runs in this order, and the first failure gives the message: kind, source, size. The
messages are the messages of the specification, so the two packages answer with the same text.

## 5. Storage layout

- The original: `{directory}/{entry_id}/original.{ext}`.
- A variant: `{directory}/{entry_id}/{variant}.{ext}`.
- `{directory}` is `CABINET_DIRECTORY`, below the tenant prefix when the app has tenants.

The extension is the lowercase extension of the name when it has 1 to 10 characters of `[a-z0-9]`,
else the extension of the MIME type, else `bin`. A variant uses the extension of its format. Names
are cleaned as `clean_file_name`.

The row stores the path of the original. Another layout can therefore be read. The `.layout` hatch
changes the layout of new files only, so an app can move to another layout over time.

A duplicate gets its own ID and its own files. On S3, the copy is a server-side copy. A duplicate
of a remote entry is a local entry.

Inside a tenant scope, the files go to the tenant's directory on `TENANCY_DISK`, and the tables are
in the tenant's database. Deleting a tenant deletes its files.

## 6. Sources

A source turns a URL into an item ID, describes the item, and says how to show it. A source stores
no bytes. The interface:

| Method | Required | Does |
| --- | --- | --- |
| `NAME` | yes | The name in the database, in JSON, and in rules. |
| `kind` | yes | The kind of an item. |
| `parse` | no | The ID in a URL, or none. |
| `is_valid_id` | no | Whether an ID is valid. |
| `resolve` | no | The title, the author, the thumbnail, the duration, and the URL. |
| `preview` | yes | How the browser shows the item. |

The sources `disk`, `record`, `link`, `youtube`, and `vimeo` are registered by default. A URL goes
to the first source that recognizes it, with `link` last. A registered source with the same name
replaces the source in its place, so `.source(Link::new().scheme(…))` configures links.

`link` never fetches the URL. This choice keeps the server from being used to reach internal
addresses, and it lets an app store an ID such as `spotify:track:…` without a reachable page. An
embed comes from the source's own template, never from user input, and its URL must start with
`https://`, so a stored link cannot inject a script into a page. `oembed::fetch` is available to
sources of all kinds.

## 7. Connectors and connections

A connector lists and reads files in an external system. A connection is one account of one
connector, stored in `cabinet_connections`. A connection shows its files in a mount folder,
such as `connections/marketing`. The crate stores nothing for a remote file until a user or code
uses it, so a mount costs only a listing.

| Method | Required | Does |
| --- | --- | --- |
| `NAME`, `LABEL` | yes | The name, such as `graph`, and the name in the browser. |
| `capabilities` | yes | Which optional methods work: `thumbnails`, `changes`, `feeds`, `search`, `oauth`. |
| `list` | yes | One page of items of a remote folder, and the next cursor. |
| `stat` | yes | One item, or none when it is gone. |
| `read` | yes | The bytes. |
| `thumbnail`, `changes`, `feed`, `search`, `oauth` | no | The optional parts. |

A connector also gives its `identity`: an ID (such as a drive item ID) or a path (such as an SFTP
path). For an ID-based system, the crate keeps the folder IDs of each path in the cache and lists
from the mount root again when the cache does not have them.

The connectors `graph`, `google`, and `dropbox` are always registered. The connectors `sftp`,
`ftp`, `webdav`, and `s3` use OpenDAL and are behind the `filesystem` feature. That feature is not a
default: OpenDAL's SFTP service pins `tokio-util` newer than a WebAssembly app can take.

Credentials are JSON, encrypted with AES-256-GCM, and stored as
`cabinet1:{base64(nonce[12] || ciphertext || tag[16])}`. The prefix is a version, so the shape can
change later. The key is HKDF-SHA256 over the app key (`APP_KEY`) with the salt `cabinet` and the
info `connections`. The two packages thus decrypt the credentials of each other when they use the
same `APP_KEY`. Credentials never go to the browser: `ConnectionData` has no credentials field.

An OAuth connector has no stored token until the callback. The state parameter is a base64url JSON
payload with an HMAC-SHA256 tag, keyed with the same HKDF key. It carries the connector, the name,
the mount, the owner, and `expires_at` (ten minutes). Nothing is stored in the cache, so the
callback works on another server of the same app.

Mounts are read-only in this version.

## 8. Remote files and the sync

A remote file becomes an entry in these steps (section 9.4 of the specification):

1. An entry with `(connection_id, external_id)` exists: the crate uses it. The unique index makes
   one entry for one remote file.
2. Else the crate makes the entry with the state `pending`, the item version, and the information
   about the item. It checks the rules of the target folder against the kind and the size.
3. A queued job copies the bytes to the disk, makes the variants, and sets the state `ready`.
   When the queue does not run, `cabinet:sync` does the same work.
4. Until the state is `ready`, the browser shows the thumbnail of the provider. After that, every
   URL serves the copy, and a page view never calls the remote system.

The download checks the size and the kind from the bytes again. A failure sets the state `failed`
and stores the message in `metadata.error`.

The sync policy chooses between a mirror and a snapshot:

| Key | Values | Default |
| --- | --- | --- |
| `on_change` | `update`: copy the new version. `keep`: keep the copy. | `update` |
| `on_delete` | `keep`: keep the copy and set `missing`. `detach`: make a local entry. `delete`: delete the entry. | `keep` |

An entry's own policy overrides the policy of the connection. When `on_delete` is `delete` and a
`restrict` reference holds the entry, the crate sets `missing` and sends `RemoteSynced` instead.

`cabinet:sync` runs on a schedule (`CABINET_SYNC_MINUTES`, default 15). It reads the changes since
the cursor for a connector with a change feed, and it does a `stat` of each entry in batches of 100
for a connector without one. It copies entries in `pending`, and it tries an entry in `failed`
again while its attempts are fewer than 5. A connection that fails authentication gets the state
`failed`; its entries keep their copies. Another error is logged, and the other connections still
sync. A sync that works clears an earlier failure.

Deleting a connection makes its entries local entries, unless the call asks to delete them. A
`detach` of an entry in `pending` copies the bytes first, so a local entry has a file. A remote
item that is gone detaches without bytes.

The crate caches a mount page for 60 seconds per connection and folder, a provider thumbnail for
one day, and the folder IDs of a path for one day. A remote listing is slow and often repeated, so
the browser stays fast without a second copy of the data.

## 9. Records and references

A record is an entry for a model of the app. The model gives a type, a key, a title, and a URL.
The entry stores the title and the URL in `metadata.info`. The same type and key serve references,
so a model can be an entry and a model with roles at the same time.

A reference says: the model `{model_type, model_key}` uses the entry in the role `{role}` at the
position `{position}`.

- `attach` on a `one` role replaces the entry that was there. `attach` on a list adds the entry at
  the end. An entry that is in the role already stays where it is.
- `sync` makes the role hold exactly the given entries, in the given order. It loads every entry
  first, so an unknown ID gives a 404 before anything changes.
- Each `attach` and `sync` checks the rules of the role for the entries that are new in it.
- A `restrict` reference refuses the deletion of the entry with a 409. A reference of a model that
  `find_record` no longer finds does not block, and a `detach` reference goes with the entry.
- Deleting a model removes its references: the app calls `references_clear()`. `cabinet:clean`
  removes the references of models that `find_record` no longer finds.
- Attaching needs `View` on the home folder of the entry. `attach_for` and `sync_for` do this
  check for IDs that a request sends.

The React `FileInput` keeps entries and sends their IDs. A hidden input `name[]` holds each ID, so
a normal form post works. The Rust handler reads the IDs and calls `sync_for`.

## 10. Variants and transformers

The variants of the app are one enum, so a URL and a folder rule take a value that the compiler
checks. Only the names reach the database and the URLs.

A transformer either makes the image in the app or builds a URL:

- `Native` resizes with the `image` crate, stores the result next to the original, and records it
  in `cabinet_entries.variants`. It works in WebAssembly. The first request for a variant makes it,
  and `cabinet:variants` makes it ahead of time.
- `Imgproxy` and `Cloudflare` store nothing and give a URL that the service resizes on request.

`cover` and `fill` give exactly the requested size, also when the original is smaller. The other
sizes never make an image larger.

## 11. The HTTP API and the authorizer

The API is closed by default. With the routes on and no authorizer, the app does not start. Each
request asks the authorizer with an action and a target:

- The actions are `View`, `Create`, `Update`, `Delete`, `Manage` (connections), and `Run(name)`
  (server actions).
- The target has the folder, and the entry, the connection, or the action name when there is one.

A move asks for `Update` on the current folder and `Create` on the target folder. A duplicate asks
for `View` on the entry and `Create` on the folder of the copy.

A refusal is a 403. A rule failure is a 422 with the folder message. A `restrict` reference is a
409. An unknown entry is a 404.

Files are served inline only for types that cannot run scripts on the origin of the app. HTML and
SVG are sent as `application/octet-stream`, with `X-Content-Type-Options: nosniff`. A signed URL
can also serve a file directly from the disk.

## 12. Events and hooks

After an operation, the crate sends a Laravel event. A listener can be queued, because each event
derives `Queueable`. The crate reports a failing listener and does not fail the change.

| Event | When | Fields |
| --- | --- | --- |
| `Adding` | Before an entry is saved. | `folder`, `name`, `kind`, `source`, `size`, `mime`, `app` |
| `Added` | After | `entry` |
| `Updating` | Before a change of an entry. | `entry`, `name`, `folder`, `position` |
| `Updated` | After | `entry` |
| `Deleting`, `Deleted` | Before and after a delete. | `entry` |
| `Duplicated` | After a duplicate. | `original`, `duplicate` |
| `FolderCreated`, `FolderUpdated`, `FolderDeleted` | After a folder changes. | `path`, or `from` and `path` |
| `Referencing` | Before an attach or a sync. | `entry`, `model_type`, `model_key`, `role` |
| `Referenced`, `Unreferenced` | After | `reference` |
| `VariantMade` | After a variant is stored. | `entry_id`, `variant`, `path` |
| `RemoteSynced` | After a remote entry changes. | `entry`, `change` (`updated`, `missing`, `detached`, `deleted`) |
| `ConnectionCreated`, `ConnectionFailed`, `ConnectionDeleted` | After a connection changes. | `connection`, and `error` |

The before-events are hooks on the provider. A hook can refuse the operation with `reject`, and the
HTTP API answers with a 422. `Adding` can change the name, the folder, and `metadata.app`.
`Updating` can change the name and the folder. The folder rules run after the hooks.

Section 9.6 of the specification names a `RemoteMissing` event. The crate does not send a separate
event: it sends `RemoteSynced` with the change `missing`.

## 13. Extension points

The provider registers the app's parts:

| Method | Registers |
| --- | --- |
| `.variants::<V>()` | The image variants of the app. |
| `.model::<M>()` | A model type with folders of its own. |
| `.fixed::<F>(base)` | Fixed folders at a path that is not a model folder, such as `shared`. |
| `.record::<P>()` / `.references::<M>()` | A placeable model, or a model with roles. |
| `.source(S)` | A source of entries. |
| `.connector(C)` | A connector of an external system. |
| `.transformer(T)` | The transformer that makes the variants. |
| `.authorize(A)` | The authorizer of the HTTP API. |
| `.action(A)` / `.without_action(name)` | A server action, or the removal of a built-in one. |
| `.before_adding(…)`, `.before_updating(…)`, `.before_deleting(…)`, `.before_referencing(…)` | A hook. |
| `.layout(…)`, `.kind_of(…)`, `.extra(…)` | Another layout, kind detection, or JSON fields. |
| `.without_migrations()` | Leaves the tables to the app, such as to each tenant's database. |

The traits to implement are `cabinet::sources::Source`, `cabinet::connectors::Connector`,
`cabinet::transform::Transformer`, `cabinet::actions::ActionHandler`, `cabinet::Authorizer`,
`cabinet::Placeable`, `cabinet::HasFolder`, and `cabinet::HasReferences`.

An app can also read and change the tables with the query builder: `cabinet::tables::table(ENTRIES)`.
The crate stays out of the way of the app's own SQL.

## 14. Checks at boot

The provider refuses to start in these conditions:

- The routes are on, and no authorizer is registered, or `CABINET_PREFIX` is not a valid prefix.
- A fixed folder uses a variant or a source that is not registered.
- Two fixed folders share a name, or two model types share a base.
- A base or a fixed folder name is not a valid path, or a base has a segment that starts with `@`.
- The disk `CABINET_DISK`, or the disk of a fixed folder, is not configured.
- An imgproxy key or salt is not hex.
- A server action has no handler, or a connector has an invalid name.
- The `cabinet_meta` version is higher than the version that the crate knows.

The check runs at every app start, for HTTP and for a command. The PHP package runs the check only
for HTTP requests and tests, so that `composer install` and `php artisan migrate` work in a new
app.

## 15. Multiple tenants

With the `tenants` feature, the app registers `cabinet::tenants::with_migrations(...)` on the
tenancy provider and `CabinetServiceProvider::new().without_migrations()`. Inside a tenant scope,
the files go to the tenant's directory on `TENANCY_DISK`, and the tables are in the tenant's
database. Outside a tenant scope, the crate uses `CABINET_DISK` and the default connection.

The PHP package gives the same prefix. An app that moves between the two packages must give the
same prefix, or the files are in another place.

## 16. Framework gaps (Laravel Rust 0.2)

- Disks are local, S3, and Laravel Cloud. There is no way to add a driver of your own, such as FTP.
- The visibility of a file is a property of the disk, not of the file.
- A request can ask for one byte range, not several.

## 17. Status

Prototype, December 2026. Tested on SQLite, PostgreSQL, and MySQL. Not yet done:

- Direct uploads to S3 with a temporary upload URL.
- Zip downloads of a selection.
- Per-entry permissions beyond the authorizer.
