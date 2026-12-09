# Cabinet 2 — the shared specification

Status: draft for review, 2026-12-10.

Two packages implement this specification:

| Package | Language | Version | Repository |
|---|---|---|---|
| `laravel-cabinet` on crates.io (crate `cabinet`) | Rust, Laravel Rust 0.2 | 0.2.0 | `rust/` |
| `mateffy/laravel-cabinet` on Packagist | PHP 8.3+, Laravel 12+ | 2.0.0 | `php/` |

Both use the same React package, `@laravel-cabinet/react` 0.2.0, in `react/`. All live in the
monorepo `mateffy/laravel-cabinet`. PHP cabinet 1 was `capevace/cabinet`. Version 2 builds on its
code, which is in `php/` with its history, under the new package name.

The two packages must be interchangeable. An app that uses one package can be rebuilt with the other
package on the same database and the same disk, with no change to the data. This document is the
contract for that.

**Normative sources.** When this document and the Rust code disagree, this document is correct and
the Rust code has a bug. When this document says "as the Rust reference", the behavior of the named
Rust function is normative, and the PHP package must give the same result. The conformance suite
(section 17) is the final check.

---

## 1. Terms

| Term | Meaning |
|---|---|
| Folder | A place for entries, named by a folder path, such as `contacts/1/photos`. |
| Model folder | The folder of one model: `{BASE}/{key}`, such as `contacts/1`. It comes from code. |
| Fixed folder | A folder that code declares, in a model folder or at a fixed path. |
| User folder | A folder that a user or code makes at run time. It is stored. |
| Mount | The folder where a connection shows its remote files, such as `connections/marketing`. |
| Feed | A virtual folder of a mount, such as `connections/teams/@recent`. |
| Entry | One item in one folder: a stored file, a source item, a remote file, or a record. |
| Source | Code that reads an item ID from a URL and describes the item. It stores no bytes. |
| Connector | Code that lists and reads files in an external system, such as SharePoint. |
| Connection | One account of one connector, stored per tenant or per user. |
| Reference | A use of an entry by a model, in a role, at a position. |
| Role | A named way that a model uses entries, such as `cover` or `gallery`. |
| Record | A model of the app that is placed in a folder as an entry. |
| Variant | A named image size, such as `thumb`. |
| Transformer | Code that makes variants or the URLs of variants. |

An entry has exactly one home folder. A reference never holds bytes. It points to an entry.

---

## 2. Folder paths

A folder path is a string of segments with `/` between them. The root is the empty string.

- A segment is 1 to 255 bytes of UTF-8.
- A segment must not be `.` or `..`, and must not contain `/`, `\`, NUL or a control character.
- A segment must not start or end with a space.
- A path has at most 512 bytes.
- Paths are case-sensitive. They are stored as given. They are not normalized to NFC.
- A segment that starts with `@` is reserved for feeds. Users and code cannot make such a folder.

As the Rust reference: `FolderPath::parse` in `src/path.rs`, with the `@` rule added.

Error messages for invalid paths: `the path \`{path}\` is not valid: {reason}`, with the reasons of
the Rust reference.

---

## 3. Folder types and rules

### 3.1 Where folders come from

| Type | JSON `kind` | Stored | Users can rename, move, delete |
|---|---|---|---|
| Structure (a parent of a declared path, such as `contacts`) | `structure` | no | no |
| Model folder | `model` | no | no |
| Fixed folder | `fixed` | no | no |
| User folder | `dynamic` | yes, in `cabinet_folders` | yes |
| Mount | `mount` | the connection, in `cabinet_connections` | no |
| Feed | `feed` | no | no |

The JSON value `dynamic` stays for compatibility. Documentation calls these folders "user folders".

### 3.2 Rules

```json
{ "accepts": ["image"], "sources": [], "max_bytes": null, "single": false, "variants": ["thumb"] }
```

- `accepts`: kinds. Empty means all kinds.
- `sources`: source names (section 8) and connector names (section 9). Empty means all.
- `max_bytes`: the largest file, or `null`.
- `single`: the folder holds one entry. A new entry replaces the old entries.
- `variants`: the variant names that images in this folder get.

The rules of a folder are the rules of the nearest fixed folder at or above it, narrowed by the stored
rules of each user folder below that fixed folder, in path order. Narrowing:

- `accepts`, `sources`: the intersection when both are not empty, else the one that is not empty.
- `max_bytes`: the smaller value.
- `single`: `true` if one of them is `true`.
- `variants`: the parent's value. A user folder cannot add variants.

A mount has the rules of its connection (`cabinet_connections.rules`), or no rules.

### 3.3 The check, and its messages

The check runs in this order. The first failure gives the message.

1. Kind: `this folder accepts {kinds}, not {kind}`. `{kinds}` is the list joined with `, `.
2. Source: `this folder accepts entries from {sources}, not from {source}`.
3. Size: `this folder accepts files of up to {max} MB, and this file has {size} MB`. Both numbers
   are `bytes / 1048576` with one decimal place.

A check failure is an HTTP 422.

---

## 4. The database

### 4.1 General rules

- **Table names are fixed.** No table prefix. The PHP package refuses to start when the cabinet
  connection has a prefix.
- **IDs are lowercase ULIDs**, 26 characters, in `string(26)` columns (`varchar(26)`), not `ulid`
  or `char` columns.
- **Timestamps are integers**: Unix seconds, UTC, in `big_integer` columns. The two frameworks store
  dates in different text formats and precisions. Integers avoid all of these differences.
  - PHP models use `protected $dateFormat = 'U'`.
  - Rust writes `Timestamp::now().as_second()`.
- **JSON** is in `json` columns, without a database default. Writers encode without escaped slashes
  and without escaped Unicode: PHP uses `JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE`. Readers
  accept any valid JSON.
- **Booleans** are not used in columns. Flags live in JSON.
- **MySQL and MariaDB**: every table uses charset `utf8mb4` and collation `utf8mb4_bin`. Paths
  and external IDs are case-sensitive, so `Images` and `images` must be two folders. Rust sets these
  on the blueprint. A search by name compares lower-cased values; it does not rely on the collation.
- **Prefix queries are case-sensitive** on every driver: `substr(column, 1, n) = prefix`, not `LIKE`.
- **Indexes** use the default names `{table}_{columns}_{index|unique}`.
- **One migration, the same file stem in both packages**: `2026_12_10_000000_create_cabinet_tables`.
  Both frameworks use the same `migrations` table, so the app that migrates first records the
  name, and the other app skips it. Each table is also made only when `has_table` / `hasTable` says
  that it does not exist.
- The table `cabinet_meta` holds `schema_version`. Both packages refuse to start when the value is
  higher than the version that they know. The value for this specification is `2`.

### 4.2 Tables

`cabinet_meta`

| Column | Type | Notes |
|---|---|---|
| `key` | string(64), primary | |
| `value` | text | |

`cabinet_folders` — user folders only

| Column | Type | Notes |
|---|---|---|
| `path` | string(512), primary | |
| `parent` | string(512), index | The parent path. The root is `""`. |
| `name` | string(255) | The last segment. |
| `rules` | json, nullable | Its own rules (section 3.2), or `null`. |
| `created_at` | big_integer | |
| `updated_at` | big_integer | |

`cabinet_entries`

| Column | Type | Notes |
|---|---|---|
| `id` | string(26), primary | |
| `folder` | string(512) | The home folder. |
| `name` | string(255) | The display name. |
| `kind` | string(16) | Section 5. |
| `source` | string(32) | `disk`, `record`, a source name, or a connector name. |
| `position` | big_integer, default 0 | The order in the folder. |
| `disk` | string(64), nullable | Set when the entry has bytes. |
| `path` | string(1024), nullable | The path of the original on the disk. |
| `mime` | string(255), nullable | |
| `size` | big_integer, nullable | Bytes. |
| `checksum` | string(64), nullable, index | SHA-256 of the original, lowercase hex. |
| `variants` | json, nullable | The variants made and stored (section 7.3). |
| `external_id` | string(512), nullable | The source item ID, or the remote item ID. |
| `connection_id` | string(26), nullable | For remote entries. |
| `version` | string(255), nullable | The remote version (etag, rev). |
| `sync_state` | string(16), nullable | `pending`, `ready`, `missing`, `failed`. Only for remote entries. |
| `synced_at` | big_integer, nullable | |
| `policy` | json, nullable | A sync policy for this entry (section 9.6), or `null` for the connection's. |
| `record_type` | string(64), nullable | |
| `record_key` | string(191), nullable | |
| `metadata` | json | Section 4.3. Never `null`: at least `{}`. |
| `created_at` | big_integer | |
| `updated_at` | big_integer | |

Indexes: `(folder, position)`, `(source, external_id)`, `(connection_id, external_id)` unique,
`(record_type, record_key)`, `(sync_state)`.

An entry owns its bytes. No two entries have the same `path` on the same `disk`. Deleting an
entry deletes its original and its variants.

`cabinet_references`

| Column | Type | Notes |
|---|---|---|
| `id` | string(26), primary | |
| `entry_id` | string(26), index | Foreign key to `cabinet_entries.id`, on delete cascade. |
| `model_type` | string(64) | The type name of the model (section 10.2). |
| `model_key` | string(191) | |
| `role` | string(64) | |
| `position` | integer | The order in the role. |
| `created_at` | big_integer | |
| `updated_at` | big_integer | |

Indexes: `(model_type, model_key, role, entry_id)` unique, `(model_type, model_key, role, position)`.

`cabinet_connections`

| Column | Type | Notes |
|---|---|---|
| `id` | string(26), primary | |
| `connector` | string(32) | Such as `graph`, `dropbox`, `google`, `webdav`. |
| `name` | string(255) | Shown in the browser. |
| `mount` | string(512), unique | The folder path of the mount. |
| `owner_type` | string(64), nullable | For a connection of one user or one model. |
| `owner_key` | string(191), nullable | |
| `config` | json | The connector settings, such as a site ID or a host. No secrets. |
| `credentials` | text, nullable | Encrypted (section 9.8). |
| `rules` | json, nullable | Rules for the mount. |
| `policy` | json | Section 9.6. |
| `state` | string(16) | `active`, `failed`, `disconnected`. |
| `error` | text, nullable | The last error, for the browser. |
| `cursor` | text, nullable | The position in the change feed. |
| `synced_at` | big_integer, nullable | |
| `created_at` | big_integer | |
| `updated_at` | big_integer | |

### 4.3 JSON in `metadata`

| Key | Set for | Value |
|---|---|---|
| `width`, `height` | images that the app can read | integers |
| `info` | source items, remote entries, records | `ExternalInfo` (section 13.2) |
| `error` | remote entries in `failed` | `{ "message": string, "attempts": integer }` |
| `app` | anything | Free for the app. Cabinet never reads or changes it. |

Other keys are reserved for cabinet.

---

## 5. Kinds

`image`, `video`, `audio`, `pdf`, `document`, `spreadsheet`, `presentation`, `archive`, `text`,
`link`, `record`, `other`.

The kind of a file comes from its MIME type, and from its extension when the MIME type gives
`other`. The MIME type comes from the first bytes of the file, and from the name when the bytes do
not say. As the Rust reference: `Kind::of_mime`, `Kind::of_extension` (`src/kind.rs`), `sniff` and
`mime_of_name` (`src/file.rs`).

Apps can replace the kind detection (section 14.3).

---

## 6. Storage layout

- The original: `{directory}/{entry_id}/original.{ext}`.
- A variant: `{directory}/{entry_id}/{variant}.{ext}`.
- `{directory}` is `CABINET_DIRECTORY` (default `cabinet`), after the tenant prefix if there is
  one (section 15).
- `{ext}`: the lowercase extension of the name when it is 1 to 10 characters of `[a-z0-9]`, else
  the extension of the MIME type, else `bin`. For a variant: the extension of its format.
- Names are cleaned as the Rust reference `clean_file_name` (`src/file.rs`).

The path is stored in `cabinet_entries.path`, so other layouts can be read. An app can change the
layout for new files (section 14.3).

---

## 7. Variants

### 7.1 Sizes

| Spec | Result |
|---|---|
| `original` | The original size. |
| `cover(w, h)` | Exactly `w × h`. Scale to cover, then crop the center. |
| `contain(w, h)` | Fits in `w × h`. Keeps the aspect ratio. |
| `fill(w, h)` | Exactly `w × h`. Stretches. |
| `width(w)` | Width `w`. The height keeps the aspect ratio. |
| `height(h)` | Height `h`. The width keeps the aspect ratio. |

A variant is never larger than the original, except `cover` and `fill`, which give the exact size.
Round to the nearest integer. As the Rust reference: `src/variant.rs` and
`src/transform/native.rs`.

Options: `format` (`webp`, `jpeg`, `png`, `avif`, or the original format), `quality` 1 to 100
(default 82).

### 7.2 Transformers

| Name | What it does |
|---|---|
| `native` | Makes variants in the app, on the first request or with `cabinet:variants`, and stores them. Rust: the `image` crate. PHP: Intervention Image 3. |
| `imgproxy` | Gives a signed imgproxy URL. Stores nothing. |
| `cloudflare` | Gives a Cloudflare Images URL. Stores nothing. |

URL formats:

- imgproxy: `{base}/{signature}/rs:{fill|fit|force}:{w}:{h}[/q:{quality}]/{base64url(original_url)}[.{ext}]`.
  The extension is there only when the variant has a format.
  The signature is HMAC-SHA256 with the key over the salt plus the path, in base64url without
  padding, as imgproxy documents. With no key, the signature is `insecure`.
- Cloudflare: `{zone}/cdn-cgi/image/width={w},height={h},fit={cover|contain|scale-down|pad},format={format}[,quality={q}]/{original_url}`.
  `fill` uses `fit=pad`, because Cloudflare cannot stretch.

### 7.3 Stored variants

`cabinet_entries.variants`:

```json
{ "thumb": { "path": "cabinet/01jf8q…/thumb.webp", "mime": "image/webp", "width": 320, "height": 320, "size": 18234 } }
```

---

## 8. Sources

A source turns a URL into an item ID and describes the item. It stores no bytes.

| Name | Accepts | `external_id` | Kind | Preview |
|---|---|---|---|---|
| `disk` | uploads, and bytes from code | — | from the file | from the kind |
| `link` | `http`, `https`, and the schemes that the app allows | the URI | `link`, or the kind of the scheme | the scheme's embed, or a link |
| `youtube` | `youtube.com/watch?v=`, `youtu.be/`, `/shorts/`, `/embed/`, `/live/` | 11-character ID | `video` | `https://www.youtube-nocookie.com/embed/{id}` |
| `vimeo` | `vimeo.com/{id}`, `player.vimeo.com/video/{id}` | digits | `video` | `https://player.vimeo.com/video/{id}` |
| `record` | records from code | — | `record` | a link to the record's URL |

As the Rust reference: `src/sources/*.rs`. A URL goes to the first source that recognizes it, with
`link` last.

Interface (the same methods in both languages):

| Method | Required | Does |
|---|---|---|
| `name` | yes | The name in the database, in JSON and in rules. At most 32 characters. |
| `kind(id)` | yes | The kind of an item. |
| `parse(url)` | no | The ID in a URL, or none. |
| `is_valid_id(id)` | no | Whether an ID is valid. |
| `resolve(id)` | no | `ExternalInfo`. A failure does not stop the entry from being added. |
| `preview(id, info)` | yes | How the browser shows the item. |

`oembed::fetch(endpoint, url)` is available to sources in both packages.

---

## 9. Connectors and connections

### 9.1 What a connector is

A connector lists and reads files in an external system. A connection is one account of a
connector. A connection shows its files in a mount folder. Nothing is stored for a remote file
until a user or code uses it.

Connectors in this version:

| Name | System | Identity | Versions | Changes | Thumbnails | Feeds |
|---|---|---|---|---|---|---|
| `sftp`, `ftp`, `webdav`, `s3` | file systems (Rust: OpenDAL, PHP: Flysystem) | the path | etag, or modified time + size | polling | no | — |
| `graph` | SharePoint, OneDrive, Teams (Microsoft Graph) | drive item ID, with the drive ID | `cTag` | delta query | yes | `@recent`, `@shared` |
| `dropbox` | Dropbox | `id:…` | `rev` | `list_folder/continue` | yes | — |
| `google` | Google Drive | file ID | `version` | `changes.list` | yes | `@recent`, `@shared` |

Teams: files of a channel are in the SharePoint library of the team, and files of a chat are in the
sender's OneDrive. Both are `graph` connections.

### 9.2 The connector interface

| Method | Required | Does |
|---|---|---|
| `name` | yes | Such as `graph`. |
| `capabilities` | yes | Which optional methods work: `thumbnails`, `changes`, `feeds`, `search`, `oauth`. |
| `list(connection, folder?, cursor?)` | yes | One page of items in a remote folder, and the next cursor. |
| `stat(connection, id)` | yes | One item, or none when it does not exist. |
| `read(connection, id)` | yes | The bytes, as a stream. |
| `thumbnail(connection, id, size)` | no | Thumbnail bytes. |
| `changes(connection, cursor?)` | no | Changed and deleted items since the cursor, and the new cursor. |
| `feed(connection, name, cursor?)` | no | The items of a feed, such as `recent`. |
| `search(connection, text, cursor?)` | no | Items that match the text. |
| `oauth` | no | The authorize URL, the code exchange, and the token refresh. |

A remote item:

```json
{ "id": "01ABC…", "parent": "01PQR…", "name": "front.jpg", "folder": false, "kind": "image",
  "mime": "image/jpeg", "size": 2516582, "version": "\"c:{…},2\"", "modified": "2026-12-10T09:00:00Z",
  "web_url": "https://acme.sharepoint.com/…" }
```

A connector gets the connection's `config`, and credentials that cabinet decrypts and refreshes.
When a connector refreshes a token, cabinet stores the new credentials.

### 9.3 Browsing a mount

`GET /folders?path={mount}/…` lists a mount or one of its folders. Remote folders become folders in
the listing. Remote files are in `remote` (section 13.2). Each remote file has an `entry_id` when an
entry for it exists. Listings are cached for 60 seconds per connection and folder. Thumbnails come
through `GET /connections/{id}/thumbnails/{item}`, cached for one day.

For connectors with IDs, a path below the mount is the chain of folder names that the user opened.
Cabinet keeps the folder IDs of each path in the cache, and lists from the mount root again when
the cache does not have them.

### 9.4 Using a remote file

A remote file becomes an entry when:

- a user picks it in a `FilePicker` or a `FileInput`, or
- a user drags it into a folder of cabinet, or
- code calls `use_remote(connection, item_id)` / `useRemote($connection, $itemId)`.

Steps:

1. If an entry with `(connection_id, external_id)` exists, cabinet uses it. A remote file has at
   most one entry.
2. Otherwise cabinet makes the entry:
   - `folder`: the mount path where the item was seen. Code can give another folder.
   - `source`: the connector name.
   - `external_id`: the item ID.
   - `version`: the item version.
   - `sync_state`: `pending`.
   - `metadata.info`: the name, the web URL and the thumbnail.
3. Cabinet checks the rules of the target folder or role against the item's kind and size. A
   failure stops the action with a 422.
4. A queued job copies the bytes to the disk with the layout of section 6, makes the variants, and
   sets `sync_state` to `ready`. When the queue is not running, `cabinet:sync` does the same.
5. Until the state is `ready`, the preview is the connector thumbnail. After that, all URLs serve
   the copy. Page views never call the remote system.

The download checks the size again, and the kind from the bytes. When it fails, the state is
`failed` and `metadata.error` gives the reason.

### 9.5 Copy to cabinet

"Copy to cabinet" makes a local entry from a remote file: `source` `disk`, no `connection_id`, no
sync. The user chooses the folder. This is for files that must stay when the remote system changes.

### 9.6 Sync policy

```json
{ "on_change": "update", "on_delete": "keep" }
```

| Key | Values | Default |
|---|---|---|
| `on_change` | `update`: copy the new version. `keep`: keep the copy that cabinet has. | `update` |
| `on_delete` | `keep`: keep the copy, set `missing`. `detach`: make it a local entry. `delete`: delete the entry. | `keep` |

An entry's own `policy` overrides the connection's `policy`. When `on_delete` is `delete` and a
reference role of the entry is `restrict`, cabinet sets `missing` instead, and sends `RemoteSynced`
with the change `missing`.

### 9.7 Sync

`cabinet:sync` (also on a schedule, `CABINET_SYNC_MINUTES`, default 15):

1. For each `active` connection with `changes`: read the changes since `cursor`, apply the policy to
   entries with a matching `external_id`, and store the new cursor.
2. For each connection without `changes`: `stat` each entry of the connection, in batches of 100.
   A different version is a change. No item is a deletion.
3. Copy the bytes of entries in `pending`, and try again entries in `failed` with fewer than 5
   attempts.

A connection that fails authentication gets the state `failed` and an `error`. Its entries keep
their copies.

Deleting a connection makes its entries local entries (`detach`), unless the call asks to delete
them.

### 9.8 Credentials

Credentials are JSON, encrypted with AES-256-GCM, and stored as text:

```
cabinet1:{base64(nonce[12] || ciphertext || tag[16])}
```

The key is HKDF-SHA256 over the app key (`APP_KEY`, base64-decoded when it starts with `base64:`),
with the salt `cabinet` and the info `connections`, 32 bytes. Both packages must use the same
`APP_KEY`. Credentials never go to the browser.

### 9.9 Connecting

- OAuth connectors (`graph`, `dropbox`, `google`):
  - `GET /connections/connect/{connector}?name=…&mount=…` redirects to the provider.
  - `GET /connections/callback/{connector}` stores the connection and redirects to `CABINET_CONNECTED_URL`.
  - The state parameter is signed and expires after 10 minutes.
- Other connectors: `POST /connections` with `config` and `credentials`.

The app keys come from the environment:

- `CABINET_GRAPH_CLIENT_ID`, `CABINET_GRAPH_CLIENT_SECRET`, `CABINET_GRAPH_TENANT` (default `common`)
- `CABINET_DROPBOX_KEY`, `CABINET_DROPBOX_SECRET`
- `CABINET_GOOGLE_CLIENT_ID`, `CABINET_GOOGLE_CLIENT_SECRET`

Scopes: Graph `offline_access Files.Read.All Sites.Read.All`. Dropbox `files.metadata.read
files.content.read`. Google `https://www.googleapis.com/auth/drive.readonly`.

Mounts are read-only in this version.

---

## 10. References

### 10.1 What a reference is

A reference says: the model `{model_type, model_key}` uses the entry in the role `{role}` at the
position `{position}`. The entry stays in its home folder. Many references can point to the same
entry.

### 10.2 Declaring roles

The model declares its roles in an enum. Each role has rules:

| Option | Meaning |
|---|---|
| `one` / `many` | One entry, or an ordered list. Default `many`. |
| `accepts`, `sources`, `max_megabytes` | As in folder rules. |
| `max` | The most entries, for `many`. |
| `on_delete` | `detach` (default): deleting the entry removes the reference. `restrict`: deleting the entry is refused. |

The `model_type` of a model is a fixed string that the app chooses, such as `listing`. In Rust it is
`Placeable::TYPE`. In PHP it is the morph alias of the model. The PHP package refuses to start when
a model with references has no morph alias. The same model must have the same type in both apps.

### 10.3 Behavior

- **Attach to a `one` role:** replaces the reference that was there.
- **Attach to a `many` role:** adds at the end. An entry that is already in the role stays where it
  is.
- **Sync** a role with a list of entry IDs: the role then holds exactly these entries, in this
  order.
- Each attach and sync checks the role's rules for the entries that are new in the role. A failure
  is a 422 with the messages of section 3.3. Too many entries:
  - for a `one` role: `the role {role} holds one entry`;
  - for a `many` role: `the role {role} holds at most {max} entries`.
- Sync with the ID of an entry that does not exist fails with 404 `no entry \`{id}\`` before it
  changes anything.
- `Referencing` fires once for each entry that is new in the role.
- `{title}` below is the record title of the model, or `{model_type} {model_key}` when it has none.
  A `restrict` reference blocks only while its model exists.
- **Deleting an entry with a `restrict` reference** is refused with 409:
  `this entry is used by {title} as {role}`.
- **Deleting an entry with only `detach` references** removes the references.
- **Deleting a model** removes its references:
  - PHP: automatically, through the `InteractsWithReferences` trait.
  - Rust: the app calls `model.references_clear()`. `cabinet:clean` removes the references of models
    that `find_record` no longer finds.

### 10.4 Access

Attaching needs `View` on the entry's home folder. Changing the model's references is the app's
own action, and the app checks it.

---

## 11. Records

A record is an entry for a model of the app (`source` `record`, `kind` `record`). The model gives a
type, a key, a title and a URL. The entry stores the title and URL in `metadata.info`.
`cabinet:refresh` updates them.

The same identity serves references (section 10.2).

---

## 12. Duplicates

`Duplicate` makes a new entry with a copy of the bytes and of the variants, in a folder that the
user chooses. The new entry has its own ID and its own files. On S3, the copy is a server-side copy.
A duplicate of a remote entry is a local entry. A duplicate of a source item or a record copies the
row only.

There are no shared bytes and no counting of entries per file.

---

## 13. The HTTP API

### 13.1 Routes

All routes are under `CABINET_PREFIX` (default `/cabinet`). Bodies are JSON, except uploads.

| Method and path | Body or query | Answer | Action |
|---|---|---|---|
| `GET /folders` | `path`, `search`, `cursor` | `Listing` | View |
| `POST /folders` | `{ parent, name }` | 201 `FolderInfo` | Create |
| `PATCH /folders` | `{ path, name? , parent? }` | `FolderInfo` | Update |
| `DELETE /folders` | `{ path }`, or the query `path` | 204 | Delete |
| `POST /entries` | multipart `folder`, `file` | 201 `Stored` | Create |
| `POST /links` | `{ folder, url, name? }` | 201 `Stored` | Create |
| `POST /remote-entries` | `{ connection, item, folder? }` | 201 `Stored` | Create |
| `GET /entries/{id}` | | `EntryDetails` | View |
| `PATCH /entries/{id}` | `{ name }`, `{ folder }`, `{ to_root: true }` or `{ position }` | `EntryData` | Update |
| `DELETE /entries/{id}` | | 204, or 409 | Delete |
| `POST /entries/{id}/duplicates` | `{ folder? }` | 201 `EntryData` | View on the entry, Create on the folder |
| `GET /entries/{id}/content` | | the bytes, inline | View |
| `GET /entries/{id}/download` | | the bytes, as an attachment | View |
| `GET /entries/{id}/variants/{variant}` | | the bytes, or a redirect | View |
| `POST /actions/{action}` | `{ entries: [id…], input? }` | `ActionResult` | Run |
| `GET /connectors` | | `ConnectorInfo[]` | View |
| `GET /connections` | | `ConnectionData[]` | Manage |
| `POST /connections` | `{ connector, name, mount, config, credentials, rules?, policy? }` | 201 `ConnectionData` | Manage |
| `PATCH /connections/{id}` | `{ name?, rules?, policy? }` | `ConnectionData` | Manage |
| `DELETE /connections/{id}` | `{ delete_entries? }` | 204 | Manage |
| `POST /connections/{id}/sync` | | 202 | Manage |
| `GET /connections/{id}/thumbnails/{item}` | `size` | the bytes | View |
| `GET /connections/connect/{connector}` | `name`, `mount` | 302 | Manage |
| `GET /connections/callback/{connector}` | the provider's parameters | 302 | — |

Uploads larger than `CABINET_MAX_UPLOAD_MEGABYTES` get a 422 with `errors.file`. A 413 from the
body limit of the server is also allowed.

Errors: `{ "message": string }`. Validation errors: `{ "message": string, "errors": { field: [string] } }`
with 422. Not allowed: 403 `this action is not allowed`. Unknown entry: 404 `no entry \`{id}\``.

### 13.2 JSON types

`react/src/types.ts` is normative for all types. Changes for version 2:

- `EntryData` gets:
  - `sync: { state, connection, synced_at, version, error: string | null } | null`. `error` is `metadata.error.message` in `failed`.
  - `extra: Record<string, unknown>` (section 14.3)
- `EntryDetails` replaces `usages` with `references: ReferenceData[]`.
- `ReferenceData`:
  `{ model_type, model_key, role, position, title: string | null, url: string | null }`.
- `Listing` gets:
  - `remote: RemoteItemData[]` (empty outside mounts)
  - `cursor: string | null`
  - `actions: ActionInfo[]`
- `FolderInfo.kind` gets `mount` and `feed`.
- `RemoteItemData` is the remote item of section 9.2 plus `connection`, `thumbnail_url` and
  `entry_id`.
- `ActionInfo`:
  `{ name, label, icon: string | null, kinds: Kind[], sources: string[], many: boolean, confirm: string | null, danger: boolean, input: ActionInput[] }`.
- `ActionResult`:
  `{ message: string | null, refresh: boolean, download_url: string | null, redirect_url: string | null, entries: EntryData[] }`.
- `ConnectionData`:
  `{ id, connector, name, mount, state, error, synced_at, policy, rules, capabilities }`. It never
  has credentials.
- `ConnectorInfo`:
  `{ name, label, oauth: boolean, capabilities: string[], config: ConnectorField[], credentials: ConnectorField[] }`.
  `ConnectorField`: `{ name, label, type: text | password | number | url | textarea, required: boolean }`.
  Fields of the file-system connectors:
  - `sftp`, `ftp`: config `host`, `port`, `username`, `root`. Credentials `password`, and `private_key` for `sftp`.
  - `webdav`: config `url`, `username`. Credentials `password`.
  - `s3`: config `bucket`, `region`, `endpoint`, `root`. Credentials `key`, `secret`.
- Remote folders are in `Listing.folders` with `kind` `mount`. `Listing.remote` holds files only.
- A later page (`cursor`) is a full `Listing`. The client appends its `folders`, `entries` and `remote`.
- Validation errors use these keys: `input.{name}` for actions; `name`, `mount`, `config.{key}`,
  `credentials.{key}` for connections.
- `POST /actions/{action}` gets `input` as an object. `copy-to-cabinet` takes `input.folder`.
- All timestamps in JSON are ISO 8601 strings in UTC, such as `2026-12-10T09:00:00Z`.

### 13.3 Access

Before each request, cabinet asks the app's authorizer:

- Actions: `View`, `Create`, `Update`, `Delete`, `Manage` (connections), `Run(name)` (custom
  actions).
- Target: the folder, and the entry, the connection or the action name when there is one.

With routes on and no authorizer, the app does not start, with the message of the Rust reference.

---

## 14. Customization

### 14.1 Server actions

An app registers actions. They show in the context menu of the browser.

| Field | Meaning |
|---|---|
| `name` | Unique, such as `send-to-client`. |
| `label`, `icon` | For the menu. `icon` is a name from the React icon set, or a URL. |
| `kinds`, `sources`, `folders` | Where the action shows. Empty means everywhere. `folders` are path prefixes. |
| `many` | The action works on a selection. |
| `confirm` | A question before it runs. |
| `danger` | Shows the action in red. |
| `input` | Fields to ask first: `{ name, label, type: text \| textarea \| select \| folder, options? }`. |
| `handler` | Gets the entries, the input and the user. Gives an `ActionResult`. |

The authorizer gets `Run(name)` before the handler runs.

Built-in actions (the names, labels and icons of the Rust reference; `download` only for `disk`;
`refresh` asks the authorizer for `Update`): `download`, `rename`, `move`, `duplicate`, `delete`, `copy-to-cabinet` (remote
entries), `refresh` (remote entries and source items), `detach` (remote entries). An app can remove
or replace them.

### 14.2 Events

Both packages send these events. Before-events can stop the action with a message (422), and some
can change it.

| Event | When | Before? | Can change |
|---|---|---|---|
| `Adding` | before an upload, link, record or remote entry is saved | yes | name, folder, metadata.app |
| `Added` | after | | |
| `Updating` / `Updated` | rename, move, reorder | `Updating` | name, folder |
| `Deleting` / `Deleted` | | `Deleting` | |
| `Duplicated` | | | |
| `FolderCreated`, `FolderUpdated`, `FolderDeleted` | | | |
| `Referencing` / `Referenced` / `Unreferenced` | attach, sync, detach | `Referencing` | |
| `VariantMade` | after a variant is stored | | |
| `RemoteSynced` | after a remote entry changes: `updated`, `missing`, `detached`, `deleted` | | |
| `ConnectionCreated`, `ConnectionFailed`, `ConnectionDeleted` | | | |

- **Rust:**
  - After-events are Laravel Rust events. Listeners can be queued.
  - Before-events are hooks on the provider: `.before_adding(|event| async { … })`.
- **PHP:**
  - After-events are Laravel events in `Cabinet\Events`.
  - Before-events are Laravel events with `reject(string $message)` and setters. Listeners run in
    the request.
- The fields of an event are the fields of the Rust crate (`rust/src/events.rs`). The PHP classes
  have the same fields: `Updated { entry }`, `VariantMade { entry_id, variant, path }`.

### 14.3 Escape hatches

| Hatch | Rust | PHP |
|---|---|---|
| Register the routes yourself, with your own middleware | `CABINET_ROUTES=false` and `cabinet::http::routes(...)` | `CABINET_ROUTES=false` and `Cabinet::routes()` |
| Another disk for one fixed folder | `#[folder(..., disk = "private")]` | `#[Folder(disk: 'private')]` |
| A custom check for one folder | `validate = path::to::fn` | `validate: MyRule::class` |
| Another storage layout for new files | `.layout(\|entry, name\| …)` | `Cabinet::layoutUsing(fn …)` |
| Another kind detection | `.kind_of(\|mime, name\| …)` | `Cabinet::kindUsing(fn …)` |
| Extra fields in entry JSON (`extra`) | `.extra(\|entry\| …)` | `Cabinet::extraUsing(fn …)` |
| Direct access to the tables | `cabinet::tables::*` and the query builder | the models `Entry`, `Folder`, `Reference`, `Connection` |
| Own sources, connectors, transformers, actions | traits | interfaces |

### 14.4 React

`CabinetProvider` takes these props. Each component also takes them, and its values win.

| Prop | Type | Does |
|---|---|---|
| `actions` | `ClientAction[]` | Adds actions to the context menu. They run in the browser. |
| `hideActions` | `string[]` | Hides actions by name, including server actions. |
| `slots` | `Partial<Slots>` | Adds UI at fixed places. |
| `components` | `Partial<Components>` | Replaces parts: `Icon`, `Tile`, `Row`, `Empty`, `Preview`. |
| `previews` | `Record<source, Component>` | Custom previews by source (exists in 0.1). |
| `on` | `Partial<Handlers>` | Callbacks: `added`, `deleted`, `updated`, `opened`, `selectionChanged`, `folderChanged`, `actionDone`, `error`. |
| `labels` | `Partial<Labels>` | All texts, for translations. |

`ClientAction`:
`{ name, label, icon?, group?, danger?, many?, when?: (ctx) => boolean, run: (ctx) => void | Promise<void> }`.
`ctx` has the entries, the folder, the client, `refresh()`, `toast(message)` and `openFolder(path)`.

Slots:
`toolbarStart`, `toolbarEnd`, `detailsTop`, `detailsBottom`, `tileBadge`, `tileFooter`, `empty`,
`previewToolbar`, `pickerFooter`, `inputFooter`. Each slot is a component that gets the context of
its place.

Theme: CSS variables `--cab-*`, listed in `styles.css`.

The React package also adds:
- the browsing of mounts and feeds;
- the "Copy to cabinet", "Refresh" and "Detach" actions;
- a `ConnectionsPanel` component to connect, list and remove connections;
- sync states on tiles: pending, missing, failed;
- `FileInput` keeps entry IDs for references. Remote files picked in it become entries through
  `POST /remote-entries`.

---

## 15. Configuration

The same environment keys in both packages:

| Key | Default | Meaning |
|---|---|---|
| `CABINET_DISK` | `local` | The disk for new files. |
| `CABINET_DIRECTORY` | `cabinet` | The directory on the disk. |
| `CABINET_CONNECTION` | the default | The database connection of the cabinet tables. |
| `CABINET_ROUTES` | `true` | Register the HTTP API. |
| `CABINET_PREFIX` | `/cabinet` | The route prefix. |
| `CABINET_MAX_UPLOAD_MEGABYTES` | `100` | The largest upload. |
| `CABINET_URL_MINUTES` | `60` | How long signed URLs work. |
| `CABINET_REMOTE_MAX_MEGABYTES` | `100` | The largest remote file to copy. |
| `CABINET_SYNC_MINUTES` | `15` | The sync schedule. `0` turns it off. |
| `CABINET_CONNECTED_URL` | `/` | Where OAuth goes back to. |
| `CABINET_IMGPROXY_URL`, `CABINET_IMGPROXY_KEY`, `CABINET_IMGPROXY_SALT` | | imgproxy. |
| `CABINET_CLOUDFLARE_ZONE` | | Cloudflare Images. |
| connector keys | | Section 9.9. |

`CABINET_DELETE_ORPHANS` is removed: an entry owns its bytes.

Defaults in both packages:
- The sources `disk`, `record`, `link` (http and https), `youtube` and `vimeo` are registered.
- The transformer is `native` when the package can make images (PHP: always; Rust: with the feature
  `native`), or `imgproxy` / `cloudflare` when their keys are set.
- Images get `metadata.width` and `metadata.height` whenever the package can read them.
- Native WebP may be lossy in one package and lossless in the other. The sizes are the same.

Tenants:
- Rust: with the `tenants` feature, files go to `tenants/{tenant}/{directory}/…`, and the tables are
  in the tenant database.
- PHP: `Cabinet::tenantPrefixUsing(fn () => …)` gives the same prefix.

An app that moves between the two packages must give the same prefix.

---

## 16. The two APIs side by side

| Task | Rust | PHP |
|---|---|---|
| Folders of a model | `impl HasFolder for Contact` + `#[derive(Folders)] enum ContactFolder` | `Contact implements HasFolder` + `enum ContactFolder: string` with `#[Folder]` |
| Attribute options | `max_megabytes = 10`, `on_delete = Restrict` | `maxMegabytes: 10`, `onDelete: OnDelete::Restrict` (camel case) |
| A fixed folder | `contact.files(ContactFolder::Photos)` | `$contact->files(ContactFolder::Photos)` |
| Upload | `.add_upload(&upload).await?` | `->addUpload($request->file('photo'))` |
| Link | `.add_url(url).await?` | `->addUrl($url)` |
| Record | `.add_record(&contract).await?` | `->addRecord($contract)` |
| Remote file | `.use_remote(&connection, item).await?` | `->useRemote($connection, $item)` |
| Variant URL | `entry.url(Variant::Thumb).await?` | `$entry->url(Variant::Thumb)` |
| Roles | `#[derive(References)] enum ListingRef` | `enum ListingRef: string` with `#[Reference]` |
| Attach | `listing.references(ListingRef::Cover).attach(&entry).await?` | `$listing->references(ListingRef::Cover)->attach($entry)` |
| Sync a role | `.sync(&ids).await?` | `->sync($ids)` |
| Read a role | `.entries().await?`, `.first().await?` | `->entries()`, `->first()` |
| Where used | `entry.references().await?` | `$entry->references()` |
| Duplicate | `entry.duplicate_to(&path).await?` | `$entry->duplicateTo($path)` |
| Register | `CabinetServiceProvider::new().model::<Contact>()…` | `config/cabinet.php` and `Cabinet::model(Contact::class)…` in a service provider |
| Access | `.authorize(cabinet::authorize_with(\|user, action, target\| …))` | `Cabinet::authorize(fn (?User $user, Action $action, Target $target) => …)` |

---

## 17. Conformance

`spec/conformance/` holds the tests that both packages must pass:

1. `schema.json`: the expected tables, columns, types and indexes for each driver. Each package has
   a test that migrates and compares.
2. `api/*.json`: requests and answers. Each package runs them against its own server. IDs, times
   and signed URLs are normalized before the comparison.
3. `cross-db.sh`, on SQLite:
   1. PHP migrates and fills a database through its API.
   2. The Rust test suite reads, changes and adds to it.
   3. The PHP suite reads the result.
   4. The same again, starting with Rust.
4. `rules.json`, `kinds.json`, `variants.json`, `paths.json`, `sources.json`: tables of inputs and
   expected outputs for the pure functions.

---

## 18. Upgrading from PHP cabinet 1

PHP only. The steps:

1. **Change the package:** `composer remove capevace/cabinet` and
   `composer require mateffy/laravel-cabinet:^2.0`. The namespace stays `Cabinet\`.
2. **Rector:** `vendor/bin/rector process --config vendor/mateffy/laravel-cabinet/php/rector.php`. The set
   `CabinetSetList::UPGRADE_2_0` changes these mechanically:

   | Cabinet 1 | Cabinet 2 |
   |---|---|
   | `HasFiles`, `InteractsWithFiles` | `HasReferences`, `InteractsWithReferences` |
   | `$model->fileRef('as')`, `fileRefs('as')` | `$model->references('as')` (a string role, allowed as a hatch) |
   | `Cabinet::attach`, `syncOne`, `syncMany` | `->references(...)->attach()`, `->sync()` |
   | renamed exceptions and facades | their new names |

3. **The agent skill `cabinet-upgrade`** (`php/skills/cabinet-upgrade/SKILL.md`, in the Composer archive) does the parts that
   need judgment:
   - declare role enums from the string roles;
   - map directories to fixed or user folders;
   - set morph aliases;
   - replace the Filament finder with the React components;
   - write the authorizer.
4. **`php artisan cabinet:upgrade`** moves the data. It can run more than once, and it has
   `--dry-run`.
   - `cabinet:directories` → `cabinet_folders`. Protected directories with a translation key are
     listed as candidates for fixed folders.
   - Media Library items and `cabinet:basic_files` → `cabinet_entries`. The bytes stay where they
     are: `disk` and `path` point to them. `--move` moves them to the layout of section 6.
   - `cabinet:file_refs` → `cabinet_references`:
     - `attached_to` → `model_type` and `model_key`;
     - `attached_as` → `role`;
     - `attached_order` → `position`.
   - The old tables stay until `cabinet:upgrade --drop-old`.
5. **The Filament UI** (`capevace/cabinet-ui`) works only with cabinet 1. A version for cabinet 2
   comes later.
