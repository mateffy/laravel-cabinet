# Notes from the Rust crate (wave 1)

The Rust crate is the reference of `spec/SPEC.md` where the specification says "as the Rust
reference". This file answers the rows of `php.md`, and states what the crate does where the
specification is open. `spec/conformance/` holds the crate's outputs for the pure functions.

Verify: `cargo test --workspace --features native` (SQLite, 83 tests) and
`cargo check -p laravel-cabinet --no-default-features --features postgres` (also `mysql`).
`scripts/check.sh` runs the static checks.

## Answers to the rows of the PHP notes

| PHP row | Rust does |
|---|---|
| 1 | Every cabinet table is `utf8mb4_bin` on MySQL and MariaDB, set on the blueprint. The specification says this. |
| 2 | The imgproxy URL adds the extension only when the variant has a format. |
| 3 | Cloudflare uses `fit=pad` for `fill` and adds `quality=`, as the conformance table. |
| 4 | `the role {role} holds one entry` for a `one` role, `the role {role} holds at most {limit} entries` for a `many` role. The specification says this in section 10.3; PHP changed to it on 2026-12-09. |
| 5 | `sync` loads its entries with `Entry::find_many`, which fails with 404 ``no entry `{id}` `` before it changes anything. |
| 6 | 409 `this entry is used by {title} as {role}`. `{title}` is the record title, or `{model_type} {model_key}` when the model has none. A `restrict` reference of a model that `find_record` no longer finds does not block. |
| 7 | `refresh` is a built-in action: label `Refresh`, icon `refresh`, `many`, authorizer `Update`, and `sources` = every registered source but `disk` (filled in by `Registry::finish`). |
| 8 | `copy-to-cabinet` and `detach` are not registered before the connectors (wave 2), as PHP. |
| 9 | `POST /entries/{id}/duplicates` without `folder` uses the entry's own folder. |
| 10 | The crate refuses a request body over `CABINET_MAX_UPLOAD_MEGABYTES` with 413 (the framework middleware `LimitUploads`, before the route). Section 13.1 allows this next to PHP's 422 with `errors.file`. |
| 11 | Default sources: `disk`, `record`, `link`, `youtube`, `vimeo`. Default transformer: imgproxy or Cloudflare when their keys are set, else `native` when the crate is built with the `native` feature, else none. As PHP. |
| 12 | **PHP must still change.** The fields are the fields of `rust/src/events.rs`. PHP has two richer events: `Updated` carries `changes`, and `VariantMade` carries the entry model instead of `entry_id`. Section 14.2 now says that both packages have the Rust fields. |

## What the crate decided where the specification is open

- **Prefix queries on PostgreSQL.** The prefix length is a literal in the SQL
  (`substr(column, 1, n)`, through `db::raw!`), because PostgreSQL has no `substr` for a bound
  `bigint`. The prefix itself is a bound parameter. SQLite, PostgreSQL and MySQL accept the literal,
  so one condition serves the three drivers and stays case-sensitive, without `LIKE`.
- **The boot check** runs for every Rust app start, HTTP or console. PHP runs it only for HTTP
  requests and tests, so that `composer install` and `php artisan migrate` work in a new app
  (`php.md`, "Boot"). The checks are the same: authorizer, schema version, table prefix, `CABINET_DISK`,
  `CABINET_PREFIX`, and a `validate` class without `FolderRule`.
- **`Registry::finish`** fills the `sources` of the built-in actions that have `for_items` after the
  app registered its sources. So `refresh` names the sources of this app, and a source that the app
  replaced keeps its place.
- **`POST /actions/{action}`** skips entry IDs that do not exist, as PHP. When no entry is left, the
  answer is 422 `choose at least one entry`.
- **`DELETE /folders`** of a path that does not exist answers 204, as PHP.
- **`PATCH /entries/{id}`** sends one `Updating` event for the whole request (name, folder,
  position), as PHP.

## Open, for wave 2

- Row 12 above: PHP matches the Rust event fields (`Updated { entry }`,
  `VariantMade { entry_id, variant, path }`). The wave 2 agents change `php/src/Events/`.
- `GET /connectors` from `react.md`: section 13.1 lists the route, so both packages implement it in
  wave 2, with `ConnectorInfo { name, label, oauth, capabilities, config, credentials }`.

## Wave 2: connectors, connections, mounts, and the sync

The Rust crate implements all of section 9. `cargo test --workspace --features native` passes with
14 integration tests of connections, mounts, remote entries, the sync, and OAuth, and
`cargo test --workspace --features native,filesystem` adds the file-system checks.
`scripts/check.sh` passes. `spec/conformance/credentials.json` is written by a unit test in
`src/credentials.rs`.

### The interface

- `Connector` has `NAME`, `LABEL`, `capabilities`, `identity`, `feeds`, `config_fields`,
  `credential_fields`, `list`, `stat`, `read`, and the optional `thumbnail`, `changes`, `feed`,
  `search`, and `oauth`, with defaults that answer “nothing”. `.connector(MyConnector)` on the
  provider replaces a connector with the same name, as sources do. The seven built-ins are
  registered by default, as `php/config/cabinet.php` does.
- The four file systems are behind the **`filesystem`** Cargo feature, which is **not** in
  `default`: OpenDAL's SFTP service requires `tokio-util` newer than a WebAssembly app can take.
  `cargo check -p laravel-cabinet --no-default-features --features sqlite,native` compiles without
  them, and the example app resolves `tokio-util` 0.7.15 again. The cloud connectors
  (`graph`, `google`, `dropbox`) add no dependency beyond `laravel::http::client`, `hmac`, `sha2`,
  `base64`, and `url`, which the crate already had.
- `read(connection, id)` has no size argument, as the specification gives it. The copy layer
  enforces `CABINET_REMOTE_MAX_MEGABYTES`, and checks the size and the kind from the bytes after the
  download, as sections 9.4 and 9.7 say.
- A connection that failed a copy keeps its state on the entry: `metadata.error` and
  `sync_state` `failed`. The browser reads `EntryData.sync.error` from `metadata.error.message`, as
  `react.md` proposes.

### Decisions the specification leaves open

- **Credentials.** `spec/conformance/credentials.json` holds `app_key`, the base64 `nonce`, the
  `plaintext` object, and the `stored` text, so the PHP package decrypts exactly what this crate
  writes. The shape does not change.
- **OAuth state.** The state is a base64url JSON payload plus an HMAC-SHA256 tag over it, keyed with
  the same HKDF key as the credentials. It carries the connector, the name, the mount, the owner,
  and `expires_at` (ten minutes). Nothing is stored in the cache, so the callback works on another
  server. A changed or expired state is a 422.
- **A successful sync clears an earlier failure**: the state returns to `active` and the error to
  `null`, as PHP does. Only `Unauthorized` (401/403 from the provider, or a token that could not be
  refreshed) sets the state `failed`; another error is logged and the entry records it, and the
  other connections still sync.
- **`on_delete: detach` of a pending entry copies the bytes first**, as PHP does, so the local
  entry has a file. A remote item that is gone detaches without bytes rather than failing, so
  removing a connection never leaves a row with a dead `connection_id`.
- **Google-native files** (Docs, Sheets, Slides, Forms) have no bytes: `read` exports them through
  `/files/{id}/export` as a PDF, and a drawing as a PNG. The remote item reports the exported form
  (`mime`, `kind`), so the copy's kind check passes and the stored entry is a PDF. PHP reports the
  native kind (`Document`) while exporting a PDF, so its copy check would refuse the file; PHP
  should report the exported form too.
- **`RemoteMissing`.** Section 9.6 names an event `RemoteMissing` when a `restrict` reference holds
  a deleted item; section 14.2 names only `RemoteSynced`. The crate dispatches
  `RemoteSynced { entry, change }` with `change` `missing`, and no separate event.
- **File-system listing** reads one level with `list_with` (OpenDAL 0.60 has no delimiter API) and
  keeps the immediate children only, folders first and then by name, as PHP's Flysystem listing
  orders them. `stat` is OpenDAL's; PHP lists the parent. The version is the etag, or the modified
  time and the size when the system has none, as the specification says.
- **SFTP** accepts an unknown host key (`known_hosts_strategy = accept`): the connect form of
  `react.md` has no known-hosts field. **S3** sets `disable_config_load` and
  `disable_ec2_metadata`, so only the connection's credentials are used.
- **Caches.** A mount's first page is cached for 60 seconds per connection and folder (a page with
  a cursor or a search is not cached), thumbnails for one day with `Cache-Control: public,
  max-age=86400`, the folder IDs of a path for one day, and Dropbox path→ID pairs for one day, so a
  deleted path finds the entry that had it.
- **Mounts that nest** are not refused: `Connection::of_mount` uses the first connection, by name,
  whose mount holds the path. Neither package can express a nested mount in the browser today.
- **`deny.toml`** allows `CC0-1.0`, which comes from OpenDAL's S3 signing through `tiny-keccak`.
