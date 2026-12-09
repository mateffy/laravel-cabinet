# Notes from the PHP package (wave 1)

These are the places where SPEC.md is open, wrong, or hard in PHP, and what
`mateffy/laravel-cabinet` 2.0 does. The Rust crate must match the "PHP does" column, or the two
packages must agree on a change. The conformance tables in `spec/conformance/` (kinds, paths, rules,
sources, variants, schema on SQLite) all pass in PHP.

## Wrong or unclear in SPEC.md

| # | Section | Problem | PHP does |
|---|---|---|---|
| 1 | 2, 4.1 | Paths are case-sensitive (section 2), but MySQL and MariaDB use `utf8mb4_unicode_ci` (section 4.1). That collation compares `Images` and `images` as equal, also in the primary key of `cabinet_folders` and in `WHERE folder = ?`. Two user folders that differ only in case collide on MySQL. Accents compare as equal too. | Uses the collation of the spec. Prefix queries use `substr(column, 1, n) = prefix`, not `LIKE`, so they are case-sensitive on SQLite and PostgreSQL. **Decided (specification section 4.1, 2026-12-09):** every cabinet table uses `utf8mb4_bin`, on the blueprint in both migrations. |
| 2 | 7.2 | The imgproxy format says `.{ext}` always. The Rust reference adds the extension only when the variant has a format. | As the Rust reference (the conformance table agrees). |
| 3 | 7.2 | The Cloudflare format lists `fit={cover\|contain\|scale-down}` and no quality. The Rust reference gives `fit=pad` for `fill`, and adds `quality=`. Cloudflare has no fit that stretches. | As the Rust reference (the conformance table agrees). |
| 4 | 10.3 | The message when a role is full is not in the spec. | As the Rust reference. PHP said `the role {role} holds at most 1 entries` for a `one` role. **Decided in the spec (section 10.3) on 2026-12-09:** `the role {role} holds one entry` for a `one` role, `the role {role} holds at most {max} entries` for a `many` role. PHP now says this. |
| 5 | 10.3 | The spec does not say what `sync` does with an ID of an entry that does not exist. The Rust reference stores the ID (on SQLite without foreign keys it stores a dangling reference; elsewhere the insert fails). | Throws `EntryNotFound`, a 404 `no entry \`{id}\``, before it changes anything. **Proposal:** the same in Rust. |
| 6 | 10.3 | The 409 message has `{title}`. A model without a title is not covered. | The title is `referenceTitle()`. By default it is `recordTitle()` of a `Placeable` model. Without one, the text is `{model_type} {model_key}`. A restrict reference of a model that no longer exists does not block, as the Rust reference. |
| 7 | 14.1 | `refresh` is a built-in action in the spec. The Rust crate does not have it yet, so `Listing.actions` differs between the packages. | Has `refresh` (label `Refresh`, icon `refresh`, `many`). Its `sources` are all registered sources except `disk`, so it shows for links, videos and records. It asks the authorizer for `Update`. |
| 8 | 14.1 | `copy-to-cabinet` and `detach` act on remote entries. Without connectors, an empty `sources` list would show them on all entries. | Not registered in wave 1. They come with the connectors. |
| 9 | 13.1 | `POST /entries/{id}/duplicates` with no `folder`: the spec says "a folder that the user chooses". | The folder of the entry, as the Rust reference. |
| 10 | 13.1 | Uploads larger than `CABINET_MAX_UPLOAD_MEGABYTES`: the Rust crate uses a middleware (`LimitUploads`), which likely answers with a 413. | A Laravel validation error: 422 with `{ message, errors: { file: [...] } }`. The texts of all validation errors are Laravel's, not the Rust crate's. |
| 11 | 15 | Rust has no default transformer and registers only the `disk` source by default. | The default transformer is `native` (imgproxy or Cloudflare when their keys are set). `config/cabinet.php` registers `link`, `youtube` and `vimeo` by default. `disk` and `record` are always registered. This changes no data, but `Listing.actions[refresh].sources` and the variant URLs depend on it. |
| 12 | 14.2 | The fields of the events are not in the spec. | As the Rust reference: `Adding(folder, name, kind, source, size, mime, app)`, `Updating(entry, name, folder, position)`, `Deleting(entry)`, `Referencing(entry, model_type, model_key, role)` (once for each entry that is new in the role), `FolderUpdated(from, path)`, `Referenced(reference)`, `Unreferenced(reference)`. `VariantMade` has the entry model instead of `entry_id`, plus `variant` and `path`. `Updated` also has `changes` (the changed columns). |

## Choices where SPEC.md is open

### Declarations

- Attributes, as the lead asked: `#[Folder(label:, accepts:, sources:, max_megabytes:, single:, variants:, disk:, validate:)]`,
  `#[Variant(cover: [w, h] | contain: [w, h] | fill: [w, h] | width: w | height: h, format:, quality:)]`,
  `#[Reference(one:, accepts:, sources:, max_megabytes:, max:, onDelete:)]`. The folder uses
  `max_megabytes` (snake case) and the role uses `onDelete` (camel case), as in the brief. A variant
  with more than one size throws.
- The value of a backed enum case is the name: the folder segment, the variant name, the role name.
  The default label is the value with a capital first letter, and `-` and `_` as spaces (as the Rust
  `title_case`).
- Marker interfaces: `Cabinet\Folders`, `Cabinet\Variants`, `Cabinet\References` (all extend `BackedEnum`).
- A model with folders implements `HasFolder`, uses `InteractsWithFolder`, and has the constants
  `BASE` and `FOLDERS`. A model with roles implements `HasReferences`, uses
  `InteractsWithReferences`, and has the constant `REFERENCES`. A record implements `Placeable`
  (`recordKey`, `recordTitle`, `recordUrl`).
- `Cabinet::model(Class::class)` registers all three: folders, roles and records. Rust has
  `.model::<M>()`, `.record::<P>()` and `.references::<M>()`.
- `model_type` and `record_type` are the morph alias (`getMorphClass()`). The boot check refuses a
  registered model with references or records whose morph alias is its class name. Code that uses
  an unregistered model without an alias fails at the call (or with Laravel's
  `ClassMorphViolationException` when the morph map is enforced).
- A string role uses the case of `REFERENCES` with that value when there is one. Else it has no
  rules: a list, `detach`.

### Boot

- The boot check runs in `booted()`, after all service providers, because apps register the
  authorizer and the morph map in their own providers.
- **It runs for HTTP requests and in tests, not in other console commands.** Else `composer install`
  (which runs `package:discover`) and `php artisan migrate` fail in a new app before the developer
  can add an authorizer. The Rust app refuses to start in all cases.
- The message is the Rust message, also the part `add \`.authorize(...)\` to the provider`. PHP has
  `Cabinet::authorize()`, not a provider method.
- The schema version check reads `cabinet_meta` once at boot. When the table does not exist (before
  the migration), the check passes.
- The check also refuses a table prefix on the cabinet connection, a `CABINET_DISK` that is not
  configured, a bad `CABINET_PREFIX`, and a `validate` class that does not implement `FolderRule`.

### Storage and data

- `variants` is `null` when no variant is stored (as Rust). `metadata` is at least `{}`.
- Record entries store `metadata.info` as `{ "title", "url" }` only, as Rust.
- Images get `metadata.width` and `metadata.height` from `getimagesize` for each upload. Rust sets
  them only with its `native` feature.
- The native transformer writes lossy WebP with the quality of the variant (default 82). The Rust
  `image` crate writes lossless WebP. The sizes are the same; the bytes differ.
- A layout closure gets the `Entry` model (with `id`, `folder`, `name`, `kind`) and the file name
  (`original.{ext}` or `{variant}.{ext}`). Rust gets a `LayoutEntry` with the same fields.
- The tenant prefix is a closure: `Cabinet::tenantPrefixUsing(fn () => 'tenants/acme')`. The
  default path is `{prefix}/{CABINET_DIRECTORY}/{id}/{file}`.
- Prefix queries (folders inside a folder) use `substr(col, 1, n) = 'path/'`. See row 1.
- Deleting a user folder that does not exist succeeds (204), as Rust.

### HTTP

- Routes have the names `cabinet.*` and the `web` middleware (`config('cabinet.middleware')`, not an
  environment key).
- Cabinet errors render as `{ "message" }` with their status for JSON requests and on cabinet
  routes. They extend Symfony's `HttpException`, so other requests get the normal Laravel page with
  the right status.
- JSON responses use `JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION`.
  Empty maps (`variants`, `extra`) are `{}`.
- `GET /entries/{id}/content` adds `X-Content-Type-Options: nosniff`. On a local disk the file comes
  with byte ranges (for video seeking); on other disks it is streamed.
- `POST /actions/{action}` ignores unknown entry IDs, as Rust; with no entries left it answers
  `choose at least one entry` (422).
- `PATCH /entries/{id}` sends one `Updating` event for the whole request (name, folder and position),
  then moves, renames and reorders.

### URLs of sources

PHP has no WHATWG URL parser. `Cabinet\Support\Url` does what the sources need, as the Rust `url`
crate does: a lowercase scheme and host, IDN hosts in ASCII, a path of at least `/` with dot
segments resolved, and the bytes outside ASCII percent-encoded. IPv6 hosts and other rare forms can
differ. The conformance table `sources.json` passes.

### Server actions

- A handler gets `(Collection $entries, array $input, ?Authenticatable $user)` and returns an
  `ActionResult` (anything else gives `{ refresh: true }`).
- `ActionInput.options` is omitted for inputs that are not `select`, as Rust.

## Not in wave 1

- Connectors, `/connections/*`, `POST /remote-entries`, `useRemote()`, `cabinet:sync`, the encryption
  of credentials, and the dispatch of `RemoteSynced` and the connection events. The event classes,
  the `Connection` model, the table and the configuration keys exist.
- The actions `copy-to-cabinet` and `detach`.
- The upgrade tools of section 18 (Rector set, `cabinet:upgrade`, the skill).
- `cabinet:clean` removes only the references of models that no longer exist, as Rust. It does not
  look for files on the disk without an entry.

## Wave 2: the connectors, connections, mounts and the sync

The PHP package implements section 9 with these decisions. The Rust crate must match them, or the
two packages must agree on a change, because the two packages read and write the same rows.

### Registration and the interface

- `Cabinet::connector(Connector $connector)` registers a connector; a connector with the same name
  replaces the earlier one, as sources do. `config/cabinet.php` has `connectors`, a list of class
  names that the container makes, with the seven built-ins as the default.
- `Cabinet\Connectors\Connector` has the required `name`, `capabilities`, `list`, `stat` and `read`.
  The optional methods live in small interfaces that a connector implements when it supports them:
  `SupportsThumbnails`, `SupportsChanges`, `SupportsFeeds`, `SupportsSearch` and `SupportsOauth`.
  A caller checks the interface; there is no method that throws `NotSupported`, because the
  capability list and the interface cannot then disagree. `capabilities()` returns
  `Cabinet\Connectors\Capability` cases: `thumbnails`, `changes`, `feeds`, `search`, `oauth`.
- `HasFields` gives `label()`, `configFields()` and `credentialsFields()` for `GET /connectors`.
  `ConnectorField` is the four keys of section 13.2 (`name`, `label`, `type`, `required`); `type` is
  `text`, `password`, `number`, `url` or `textarea`. React's `builtinConnectors` and the Rust crate
  both use `url` for the WebDAV URL and the S3 endpoint, so the server does too. The labels match
  React and the Rust crate: `Microsoft 365`, `Google Drive`, `Dropbox`, `SFTP`, `FTP`, `WebDAV`,
  `Amazon S3`.
- A connector whose `list` navigates by remote folder ID (Graph, Drive) implements the marker
  `UsesFolderIds`; the file systems navigate by path. Dropbox also accepts a path, so the PHP
  connector keeps using paths, while the Rust crate's `Identity::Id` caches its folder IDs. The
  folder ID cache is not persisted, so the two agree on the rows.

### Remote IDs and versions (the rows both packages share)

| Connector | `external_id` | `version` |
|---|---|---|
| `sftp`, `ftp`, `webdav`, `s3` | the path in the file system, relative to the configured root | the etag when the adapter gives one, else `{modified unix seconds}:{size}` |
| `graph` | `{drive id}:{item id}`; a drive of the account is its drive ID | `cTag` |
| `dropbox` | the Dropbox file ID, such as `id:abc…` | `rev` |
| `google` | the Drive file ID | `version` |

`parent` uses the same form as `id`. `modified` is ISO 8601 text in UTC, as section 13.2 says.
A Graph mount root lists the drives of the account (`/me/drives`); a drive item is a folder whose
`id` is the drive ID, and its children come from `/drives/{drive}/root/children`. The Graph change
cursor is the JSON text `[{"drive":"…","link":"…"}]`, one delta link per drive. The Google page
cursor is the full URL of the next page, and its queries carry `supportsAllDrives=true`. The Dropbox
change feed lists the root recursively on the first call, and resolves the ID of a deleted path
from the cache `cabinet:connections:{id}:dropbox:{path}` (one day), which every listing fills.

### The connections model

- `Connection::credentials()` decrypts and caches; `Connection::putCredentials()` encrypts and
  saves. The `credentials` column never goes to JSON (`$hidden`).
- `Connection::policy()` is a `SyncPolicy`; `Connection::rules()` a `Rules`. A connection with no
  rules gives empty rules; `ConnectionData.rules` is then `null`.
- `Connection::forPath($path)` finds the connection whose mount holds the path. `state` `active`,
  `policy` `{on_change: update, on_delete: keep}` and `config` `{}` are the defaults of a new row.
- Deleting a connection detaches its entries, unless `delete_entries` asks to delete them. A detach
  sets `source` `disk` and clears `connection_id`, `external_id`, `version`, `sync_state`,
  `synced_at` and `policy`. It sends `RemoteSynced` with `detached`.

### Credentials

`Cabinet\Connectors\Credentials` writes `cabinet1:{base64(nonce[12] || ciphertext || tag[16])}` with
`openssl_encrypt` and `aes-256-gcm`, and reads it with `openssl_decrypt`. The key is
`hash_hkdf('sha256', $appKey, 32, 'connections', 'cabinet')`, with `APP_KEY` base64-decoded when it
starts with `base64:`. The JSON inside is written like every other cabinet JSON
(`JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE`). `encrypt()` takes an optional nonce, so a test
can fix it. A `decrypt()` failure is a `Misconfigured` error.

### The sync policy

`Cabinet\Connectors\SyncPolicy` reads `{on_change, on_delete}` with the defaults of section 9.6 and
ignores unknown values. `SyncPolicy::of($entry)` takes the entry's own `policy` when it is set, else
the connection's.

### Mounts and listings

- `Listing::of()` detects a connection for the path. Remote folders become `FolderInfo` with `kind`
  `mount` and `editable: false`. Feeds are the folders `@recent` and `@shared` at the mount root,
  for a connector with the `feeds` capability and the `SupportsFeeds` interface (`feed()` gets the
  name without `@`). A connection also appears as a `mount` folder in the listing of the folder
  that holds it.
- Remote files are in `remote`. `entry_id` is set when an entry with `(connection_id, external_id)`
  exists, wherever its home folder is. `thumbnail_url` is the cabinet thumbnail route for a
  connector with thumbnails, else `null`.
- A listing page is cached for 60 seconds per connection, folder and cursor. A thumbnail is cached
  for one day. For a connector with folder IDs, `Remote` caches the folder ID of each path for one
  day and walks down from the mount root when the cache lost it.
- Mounts are read-only: `Folder::add()` (upload, bytes, URL, source item, record) and the folder
  create, rename, move and delete methods refuse a path inside a connection's mount with the 422
  `mounts are read-only`. `Folder::addRemote()` and the remote entry route are the way in.

### Remote entries and the sync

- `Folder::useRemote($connection, $itemId, $folder?)` and `POST /remote-entries` reuse the entry of
  `(connection_id, external_id)`, else make one with `source` = the connector name, `sync_state`
  `pending` and `metadata.info` `{title, url, thumbnail}`. The folder must be inside the mount, as
  the Rust reference, and the item must be a file (`no remote file \`{id}\``). The job
  `CopyRemoteEntry` copies the bytes with the layout of section 6 and makes the variants;
  `cabinet:sync` copies entries that are still `pending` and retries `failed` ones below 5 attempts.
  `POST /remote-entries` answers 201 with `Stored` for a new entry and for one that exists.
- The copy checks `CABINET_REMOTE_MAX_MEGABYTES` while it reads, compares the size with the one from
  `stat` (`the remote file changed while copying: {size} bytes, not {expected}`), sets `mime`,
  `size`, `checksum` and `kind` from the bytes again, and refuses a kind that differs from the
  remote item (`the remote file is {kind}, not {remote}`). A failure writes `metadata.error`
  `{message, attempts}` with `sync_state` `failed`. `EntryData.sync.error` is
  `metadata.error.message`. The copy writes a `.part` file first, so a failed copy leaves the copy
  that cabinet already has alone; the Rust crate deletes the old copy first.
- `cabinet:sync` reads the change feed for a connector with `changes`, stores the new `cursor`, and
  applies the policy. For the others it stats the entries of the connection in batches of 100. A
  different `version` is an update; no item is a deletion. A connection whose authentication fails
  gets `state` `failed`, `error`, and the `ConnectionFailed` event; its entries keep their copies.
  `CABINET_SYNC_MINUTES` (default 15, `0` off) schedules `cabinet:sync`.
- `on_change` `update` sets `sync_state` `pending`, copies the bytes at once, and sends
  `RemoteSynced` `updated` when the copy is ready; `keep` does nothing. `on_delete` `keep` sets
  `missing` and sends `missing`; `detach` makes the entry local and sends `detached`; `delete`
  deletes the entry and sends `deleted`, unless a `restrict` reference holds it: then it sets
  `missing` and sends `missing`.
- `copy-to-cabinet` reads the bytes again and makes a local entry (`source` `disk`, no connection,
  no sync) in `input.folder`. `detach` makes a remote entry local. `refresh` stats a remote entry
  again and copies it when the version changed, and resolves a source item again as before.

### OAuth

- `GET /connections/connect/{connector}?name=…&mount=…` needs `Manage` on the mount and redirects
  to the connector's authorize URL. The mount is required (`give the connection a mount`); the name
  defaults to the connector's label. The `state` is a signed URL of the callback route
  (`URL::temporarySignedRoute`, 10 minutes), so the callback reads `name` and `mount` from it and
  refuses a bad or expired state with 403.
- `GET /connections/callback/{connector}` refuses a provider error (`the provider refused: {message}`),
  a missing state (`the callback has no state`), a state of another connector and a missing code
  (`the callback has no code`); then it exchanges the code, stores the connection (409
  `a connection is at \`{mount}\` already` when the mount is taken), sends `ConnectionCreated` and
  redirects to `CABINET_CONNECTED_URL`. The callback asks the authorizer for nothing, as the route
  table says.
- Credentials are `{access_token, refresh_token, expires_at}` for the three providers. A connector
  refreshes the token when it is expired or a request answers 401, and stores the new credentials
  through `Connection::putCredentials()`. An OAuth connector cannot be created through
  `POST /connections` (`connect \`graph\` through \`/connections/connect/graph\``).

### Search

Graph and Google implement `SupportsSearch` and list the `search` capability; Dropbox and the file
systems do not, as the Rust crate. `GET /folders?path=…&search=…` uses the connector's search at the
mount root when it has one, and filters the page by name everywhere else.

### Open with the Rust crate

- The Rust file-system connectors list with OpenDAL, whose `list` reads a folder recursively; PHP
  lists one level, as the browser needs. The Rust crate should switch to `list_with(..).recursive(false)`.
- PHP reads a Google-native file through `/files/{id}/export?mimeType=application/pdf`; the Rust
  crate only uses `alt=media`, so it cannot copy a Google Doc. The rows are the same when the file
  has bytes.
- PHP marks a connection `failed` only when the failure is an authentication failure; the Rust crate
  marks it `failed` on every sync error, which stops the schedule for a transient error.
- PHP detaches a `pending` entry by copying it first; the Rust crate's detach leaves the entry
  without bytes.

## Wave 2b: the upgrade tools of section 18

The Rector set, `php artisan cabinet:upgrade` and the skill `cabinet-upgrade`. The places where
section 18 is open, and what PHP does:

| # | Section | Problem | PHP does |
|---|---|---|---|
| 1 | 18 | The section names the v1 tables `cabinet:directories`, `cabinet:basic_files` and `cabinet:file_refs`. The task brief writes `cabinet_directories` and so on. The v1 code in this repository uses the colon. | The command reads `cabinet:directories` when it exists, else `cabinet_directories` (and the same for the other two). The fixture migrations are the v1 files, with the colon. |
| 2 | 18 | The v1 `create_cabinet_file_refs_table` migration adds `index(['attached_to_type', 'attached_to_id'])` after `nullableUuidMorphs` has made the same index. The migration fails on SQLite and MySQL. | The fixture copy in `php/tests/Fixtures/cabinet1` leaves the duplicate index out, with a comment. The production migration is unchanged. |
| 3 | 18 | The Media Library items are rows of `media`. The old cabinet directory model class and its morph alias are not in the v2 config, so the command cannot tell a cabinet media item from a media item of an application model by type. | A media row is a cabinet file when its `model_id` is the id of a row in the v1 directories. The id of a directory is a UUID, so it does not collide with the numeric key of an application model. Media conversions and media items of other models are left alone. |
| 4 | 4.1, 18 | V2 entry IDs are 26-character lowercase ULIDs. The v1 basic files have UUIDs, and media items have integer IDs, so the ID cannot stay. | The command makes a new ULID for each entry and keeps the old identity in `external_id`: `media:{id}` or `basic:{id}`. A second run finds the entry by that value, so it changes nothing. No other code reads `external_id` for a `disk` entry. |
| 5 | 10.2, 18 | V1 `attached_as` is nullable. V2 `cabinet_references.role` is not. | A reference without a role gets the role `default`. The Rector rule writes the same role for `Cabinet::attach($file, to: $model)`. |
| 6 | 18 | V1 `cabinet:file_refs` has a `source` and a `model_type`/`model_id` for the file itself. Section 18 only names `attached_to`, `attached_as` and `attached_order`. The file has to become an entry_id. | The command resolves the entry from the v1 `source` and `model_id` (`spatie-media` → media item, `basic` → basic file), else from `disk` and `path` when exactly one entry has those. A reference that it cannot resolve is skipped with a warning. |
| 7 | 18 | The old Media Library conversions are files next to the original. Section 18 does not say what happens to them. | Without `--move`, `variants` is `null`; the old conversions stay on the disk and are not read. With `--move`, the original moves and the app's variants are made again. The old conversions stay where they were, and the Media Library rows stay, because that table belongs to the application. |
| 8 | 18 | "A protected directory with a translation key is listed as a candidate for a fixed folder; do not guess." It does not say what happens to the rows inside it. | The command skips the candidate and everything inside it, and lists each skipped entry. `--drop-old` does not drop while a candidate or a skipped record remains, so nothing is lost. |
| 9 | 18 | "`--drop-old` drops the old tables." It does not say whether an incomplete run may drop them. | It does not. The old tables stay while the plan has a skipped record or a fixed folder candidate. The Media Library table is never dropped. |
| 10 | 18 | The renamed facades are not named. In v1 the only facade is `Cabinet\Facades\Cabinet`, and v2 has the same class. | The facade class does not change. The Rector rule changes the calls on it (`attach`, `syncOne`, `syncMany`), not the class. `all_file_refs()` has no v2 equivalent and is not renamed; the skill tells the agent to replace it by hand. |
| 11 | 18 | The section says `--move` "makes the variants". It does not say which transformer. | The transformer of the app (`CABINET_IMGPROXY_URL`, `CABINET_CLOUDFLARE_ZONE`, else `native`), and only the variants that the app registers with `Cabinet::variants()` or `Cabinet::variant()`. The command runs `Entry::makeVariant()` for each one. |

### Decisions

- The Rector set is `Cabinet\Rector\CabinetSetList::UPGRADE_2_0`, and `php/rector.php` is the
  config that an app points at. The set uses Rector's `RenameClassRector` for the interfaces,
  traits and exceptions, and two small rules of the package for the calls. The configuration
  processes the current directory when Rector gets no path, and skips `vendor`, `node_modules`,
  `storage` and `bootstrap/cache`.
- The command writes `metadata` `{}`. It does not read the old conversions, and it does not compute
  a `checksum`. `size` comes from the media row, else from the disk.
- A `local-disk` reference has no row of its own. It maps to an entry only when exactly one entry
  has the same `disk` and `path`. Other `local-disk` references are skipped with a warning.
- The command reads the v1 colon tables when they exist, else the underscore tables. It reports
  what it would do before it writes. `--dry-run` writes nothing, including no files with `--move`.
- The path of a Media Library item is `{media id}/{file_name}`, the default path generator of the
  Media Library. The command cannot ask the Media Library for the path because the package is not a
  dependency of cabinet 2. An app with a custom path generator must correct `cabinet_entries.path`
  for those entries. The skill says so.
- A basic file without a directory goes to the root folder. A media item is a file of cabinet only
  when the id in `media.model_id` is a row of the v1 directories; a media item of an application
  model is not moved.
- The fixture migrations of the v1 tables have numeric prefixes. The copied files of v1 sort
  `basic_files` before `directories`, and `basic_files` has a foreign key to `directories`. With the
  prefixes, the fixture builds the v1 database on MySQL too.

## The end-to-end test and the coverage (wave 4)

- `php/tests/e2e/run.sh` runs the package in a real `testbench serve` process: a temporary SQLite
  database, a temporary local disk, and real HTTP over TCP from `php/tests/e2e/scenario.php`. It
  exits non-zero on the first failed check, and `E2E_REPORT=file` also writes the transcript.
- The fixture app is `php/workbench/`: one `Contact` with the fixed folders `images`, `documents`
  and `avatar`, the roles `avatar`, `attachments` and `locked` (`OnDelete::Restrict`), an
  authorizer that refuses the folder `forbidden`, and the test routes `/_test/ping`,
  `/_test/contacts` and `/_test/references`. `run.sh` writes a `testbench.yaml` in a temporary
  work directory that names the two providers and the two migration paths, so the package's own
  `testbench.yaml` stays as the tests use it.
- The work directory is the testbench working path, so the run does not touch `vendor/` or the
  database of another run: `sys_get_temp_dir()`, a free port, and a symlink to the repository's
  `vendor/` (testbench resolves its vendor path from the working path).
- The files at `php/tests/e2e/fixtures/` are checked in: a 64 × 48 PNG and a one-page PDF.
  `php/tests/e2e/fixtures/make.php` writes them again when they must change. The scenario asserts
  the served bytes against the file on disk, and a `Range: bytes=0-9` request against the slice.
- Coverage: 100% of the executable lines of `php/src` is not reached. The 11 lines that remain are
  defensive: a guard that the type system makes unreachable, a PHP function failing, a row that
  disappears between the plan and the write, and a Laravel exception that comes before the check of
  the package. The `.cache/missing.php` helper of a coverage run prints them with their reasons.
- `phpunit.xml.dist` sets `memory_limit` to 1G: the in-process Rector test boots Rector, which
  needs more than the default 128M when PCOV is on.
