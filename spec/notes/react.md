# Notes from the React package (wave 1)

These are the places where SPEC.md is open or wrong, and what `@laravel-cabinet/react` 0.2.0 does.
Both backends must match the "React does" column. If a backend must do something different,
change the React package too.

## Wrong or unclear in SPEC.md

| # | Section | Problem | React does |
|---|---|---|---|
| 1 | 13.2 | It says `packages/react/src/types.ts` is normative. The path is `react/src/types.ts`. | — |
| 2 | 9.2, 13.2 | The remote item example has `"modified": 1765366800` (Unix seconds). 13.2 says all JSON timestamps are ISO 8601. | `RemoteItemData.modified: string \| null`, ISO 8601. |
| 3 | 13.1 | `DELETE /folders` takes `{ path }` in the body. The Rust crate 0.1 reads `?path=`. | Sends both: the query `?path=` and the body `{ "path": … }`. |
| 4 | 13.2 | `ActionInfo.input` items: `options?` has no shape. | `options: { value: string, label: string }[] \| null`. Omitted or `null` for non-select inputs. |

## Open points and the choices of the React package

### Listing

- **Remote folders.** 9.3 says remote folders "become folders in the listing". React expects them in
  `folders` as `FolderInfo` with `kind: "mount"`, `editable: false`, and `path` = the listing path +
  `/` + the folder name. `remote` holds files. If a backend also sends a folder item in `remote`
  (`folder: true`), React shows it as a folder with that path, but backends should not rely on this.
- **Kind of a folder inside a mount:** `mount`. Feeds: `feed`. The mount root: `mount`.
- **Remote files with an entry.** A mount listing has the entries whose home folder is the mount path in
  `entries`, and all remote files in `remote`. When a remote file has an `entry_id` that is in
  `entries`, React shows only the entry. A remote file with an `entry_id` of an entry elsewhere shows as a
  remote file.
- **Paging.** `GET /folders?path=…&cursor=…` returns the next page as a full `Listing`. React adds the
  `folders`, `entries`, and `remote` of the page to the first page (deduplicated by path, ID, and
  `connection:id`) and takes the new `cursor`. `folder`, `breadcrumbs`, `rules`, and `actions` of later
  pages are ignored. `search` is sent with the cursor too.
- **Rules line.** React does not show the rules line in mounts and feeds.

### Remote files

- **`POST /remote-entries` `folder`.** React always sends `folder`:
  - When the user picks a remote file in `FilePicker` / `FileInput`: the path of the mount folder where
    the user saw the file (the listing path, such as `connections/marketing/Campaigns`).
  - When the user drags a remote file to a folder, or uses **Add to folder…**: that folder.
  Backends must accept a path inside a mount as `folder` and check the mount rules there.
- **Answer.** 201 with `Stored` for a new entry. For an entry that exists (step 1 of 9.4), React accepts
  200 or 201 with `Stored` and `replaced: []`.
- **Mounts are read-only.** React hides New folder, Upload, and Add link in `mount` and `feed` folders,
  and does not take drops there.
- **Pending copies.** React reloads the listing every 5 seconds while an entry in it has
  `sync.state = "pending"`.

### Built-in server actions

- `copy-to-cabinet`, `refresh`, and `detach` run through `POST /actions/{name}`:
  - `copy-to-cabinet`: `{ "entries": [...], "input": { "folder": "<path>" } }`. Makes a local entry in
    `folder` for each entry (section 9.5). Return the new entries in `ActionResult.entries` and
    `refresh: true`.
  - `refresh`: `{ "entries": [...] }`, no `input`. Remote entries: stat and copy again if the version
    changed. Source items: resolve `info` again.
  - `detach`: `{ "entries": [...] }`, no `input`. Makes remote entries local entries.
- React has its own UI for all eight built-in actions. `download`, `rename`, `move`, `duplicate`, and
  `delete` use their own routes (`GET …/download`, `PATCH /entries/{id}`, `POST …/duplicates`,
  `DELETE …`), not `/actions`. React never shows a built-in name twice.
- **Which built-ins show.** If `Listing.actions` contains at least one built-in name, React treats the
  list as complete for the built-ins: a built-in shows only when it is listed. If the list has no
  built-in name, all built-ins show. Both backends list their built-ins today, so an app removes a
  built-in on the server and it goes away in the menu. The F2 and Delete keys still use the routes.
- React's conditions for the sync built-ins: `copy-to-cabinet` and `detach` for entries with
  `sync !== null`, `refresh` for entries with `sync !== null` or a source that is not `disk` or
  `record`. If the server lists one of them, React also applies its `kinds`, `sources`, and `many`, and
  uses its `label`, `icon`, `confirm`, `danger`, and `input`. For the route built-ins React uses its own
  labels (for translation) and ignores the server's `input` (such as `rename`'s `name`).
- PHP lists `copy-to-cabinet` and `detach` only with connectors. That works with the rule above.
- **Folders.** Server actions apply to entries only, never to folders or remote files that are not
  entries yet.
- **Validation errors.** React shows field errors under the inputs for the keys `input.{name}` and
  `{name}`. Backends should use `input.{name}` (Laravel's dotted key for nested input).

### Duplicates

- `POST /entries/{id}/duplicates` without `folder` (body `{}`) duplicates into the entry's own folder.
  React always asks for a folder and sends it.

### Connections

- **Connector list (missing in the spec).** The connect form needs the connectors, whether each uses
  OAuth, and their config and credential fields. The spec has no route for this. React ships
  `builtinConnectors` and takes a `connectors` prop. Proposal for version 2.1:
  `GET /connectors` → `[{ name, label, oauth, capabilities, config: Field[], credentials: Field[] }]`.
- **Config and credential keys** of the built-in connectors. Both backends must read these keys:

  | Connector | `config` | `credentials` |
  |---|---|---|
  | `sftp` | `host`, `port` (number), `username`, `root` | `password`, `private_key` |
  | `ftp` | `host`, `port` (number), `username`, `root` | `password` |
  | `webdav` | `url`, `username` | `password` |
  | `s3` | `bucket`, `region`, `endpoint`, `root` | `key`, `secret` |
  | `graph`, `google`, `dropbox` | OAuth only, `{}` | OAuth only |

  Empty fields are not sent.
- **Mount path.** React suggests `connections/{slug of the name}`. The user can change it.
- **Validation errors** of `POST /connections`: React shows them under the fields for the keys
  `name`, `mount`, `config.{key}`, and `credentials.{key}`.
- **`DELETE /connections/{id}`** always has the body `{ "delete_entries": true | false }`.
- **`POST /connections/{id}/sync`**: React accepts 202 with or without a body.
- **`ConnectionData.rules`**: typed as `Rules | null`. **`policy`**: `{ on_change, on_delete }`.
  **`capabilities`**: `("thumbnails" | "changes" | "feeds" | "search" | "oauth")[]`.

### Entries

- **Sync error message.** `EntryData.sync` has no error text, so the UI can only say "Sync failed".
  Proposal: add `sync.error: string | null` from `metadata.error.message`.
- **Original link.** The details panel links to `info.url` for remote entries as "Open original". 9.4
  says `metadata.info` has "the web URL", so backends should put the item's `web_url` in `info.url`.
- **References.** React reads `EntryDetails.references` and treats a missing field as `[]`. A reference
  without `title` shows as `{model_type} {model_key}`.

### Version 1 servers

React fills missing `remote`, `cursor`, and `actions` with `[]`, `null`, and `[]`, so a listing of a
version 1 server still works. There is no other compatibility with version 1.
