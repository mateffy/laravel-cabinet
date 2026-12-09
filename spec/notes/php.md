# Notes from the PHP package (wave 1)

These are the places where SPEC.md is open, wrong, or hard in PHP, and what
`mateffy/laravel-cabinet` 2.0 does. The Rust crate must match the "PHP does" column, or the two
packages must agree on a change. The conformance tables in `spec/conformance/` (kinds, paths, rules,
sources, variants, schema on SQLite) all pass in PHP.

## Wrong or unclear in SPEC.md

| # | Section | Problem | PHP does |
|---|---|---|---|
| 1 | 2, 4.1 | Paths are case-sensitive (section 2), but MySQL and MariaDB use `utf8mb4_unicode_ci` (section 4.1). That collation compares `Images` and `images` as equal, also in the primary key of `cabinet_folders` and in `WHERE folder = ?`. Two user folders that differ only in case collide on MySQL. Accents compare as equal too. | Uses the collation of the spec. Prefix queries use `substr(column, 1, n) = prefix`, not `LIKE`, so they are case-sensitive on SQLite and PostgreSQL. **Proposal:** use `utf8mb4_bin` for `cabinet_folders.path`, `cabinet_folders.parent` and `cabinet_entries.folder`, or for all tables. |
| 2 | 7.2 | The imgproxy format says `.{ext}` always. The Rust reference adds the extension only when the variant has a format. | As the Rust reference (the conformance table agrees). |
| 3 | 7.2 | The Cloudflare format lists `fit={cover\|contain\|scale-down}` and no quality. The Rust reference gives `fit=pad` for `fill`, and adds `quality=`. Cloudflare has no fit that stretches. | As the Rust reference (the conformance table agrees). |
| 4 | 10.3 | The message when a role is full is not in the spec. | `the role {role} holds at most {limit} entries`, as the Rust reference. For a `one` role the limit is 1, so the text is "at most 1 entries". **Proposal:** `holds at most 1 entry` / `holds at most {n} entries`, in both packages. |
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
