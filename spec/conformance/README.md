# The conformance tests

Both packages must pass these files. `spec/SPEC.md` section 17 says what they cover.

| File | What it holds | Who checks it |
|---|---|---|
| `schema.json` | the tables, columns, types and indexes of the migration, per driver | both packages |
| `kinds.json`, `paths.json`, `rules.json`, `variants.json`, `sources.json` | inputs and expected outputs of the pure functions | both packages |
| `credentials.json` | an encrypted credentials record, from a fixed app key and nonce | PHP decrypts what Rust wrote |
| `api/*.json` | requests and answers of the HTTP API | each package runs them against its own server |
| `cross-db.sh` | one SQLite database, filled by PHP, changed by Rust, read by PHP, and the reverse | both packages |

The Rust crate is the reference: its tests write the tables (`CABINET_WRITE_CONFORMANCE=1`) and the
PHP package asserts the same values. A change to a table is a change to `spec/SPEC.md` first.

## `api/*.json`

One file is one scenario. Each package runs the steps in order against its own server, on an empty
database, with the fixture app below.

```json
{
  "name": "folders",
  "app": { "model": "contact", "authorizer": "allow-all" },
  "steps": [
    {
      "request": { "method": "POST", "path": "/cabinet/folders", "body": { "parent": "", "name": "Acme" } },
      "status": 201,
      "json": { "path": "acme", "name": "Acme", "kind": "user", "editable": true, "created_at": "<time>" },
      "capture": { "folder": "path" }
    },
    {
      "request": { "method": "GET", "path": "/cabinet/folders", "query": { "path": "{{folder}}" } },
      "status": 200,
      "json": { "folder": "acme", "entries": [], "remote": [], "cursor": null }
    }
  ]
}
```

- **`request`**: `method`, `path` (after `CABINET_PREFIX`), `query`, `body` (JSON), or `multipart`
  with `fields` and `file` (`{ "name": "photo.png", "content_hex": "89504e47…" }`). `headers` for
  the rare request that needs one.
- **`status`**: the expected status code. `json`: the expected body. Every key that the body has
  must be in `json`, and the other way around; the values must be equal, after normalization.
- **`body`**: the exact text of the answer, for the routes that answer with bytes rather than
  JSON, such as `content`, `download` and a connector thumbnail. Leave `json` out for those.
- **`capture`**: `{ "name": "path.in.the.body" }` stores a value for `{{name}}` in a later step. The
  runner reads the captures before it compares the body, so a step may use its own ID in its
  `json`. A `{{name}}` inside a string is replaced, and a string that is only `{{name}}` keeps the
  value's type.
- **`subsequence`**: a list of paths in the same notation as the difference output, `"$"` for the
  whole body and `"$.actions[5].sources"` for a list inside it. For those lists, every item of
  `json` must match an item of the answer, in the same order, and the answer may have more items.
  This is only for the lists that a build adds built-in connectors to: the connectors of
  `GET /connectors`, and the `sources` of `refresh`, `copy-to-cabinet` and `detach`, which gain
  `sftp`, `ftp`, `webdav` and `s3` when the crate is built with the `filesystem` feature. Every
  other key and every other list still compares exactly.
- **Normalization.** These strings match any value of their kind, so two packages agree without
  copying IDs and times into the file:

  | In the file | Matches |
  |---|---|
  | `"<id>"` | a 26-character ULID |
  | `"<time>"` | an ISO 8601 UTC text, such as `2026-12-10T09:00:00Z` |
  | `"<url>"` | an absolute URL, including a signed one |
  | `"<hash>"` | a hex digest |
  | `"<any>"` | any value, of any type |

- A step may have `"skip": ["php"]` or `"skip": ["rust"]` for a behavior that only one package has,
  with a `"why"`. This is the last resort; prefer changing `spec/SPEC.md` and both packages.

### The fixture app

Both runners build the same app, so the same request means the same thing:

- One model, `Contact`, at `contacts` (id `1` is "Acme Corp", `2` "Globex"), with a fixed folder
  `photos` (accepts images, `single`) and a fixed folder `documents` (accepts `document`, `pdf`,
  `text`), and a role enum with `cover` (`one`), `gallery` (`many`, `max = 3`) and `contract`
  (`one`, `restrict`).
- An authorizer that allows everything, but refuses the folder `secret` and the action
  `forbidden`, for the tests of 403. The app registers the custom actions `shout` (an input and a
  result) and `forbidden` next to the built-in ones.
- The `disk` source, and a `test` connector that serves a fixed remote tree, so the mount tests do
  not call a real system. The remote files are `front.png` (`f1`, 69 bytes), `brief.pdf` (`f2`) and
  the folder `Campaigns` (`d1`) with `logo.png` (`f3`) inside it.
- A fixed app key
  (`base64:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=`, the one of
  `credentials.json`), so the signed URLs and the credentials are the same in both packages.
- The app replaces the default connectors with `graph`, `google`, `dropbox` and `test`. The Rust
  crate also registers `sftp`, `ftp`, `webdav` and `s3` when it is built with the `filesystem`
  feature; the two lists that then grow use the `subsequence` option above, so the fixtures pass
  with and without it.
- The API has no route for references, so both runners add `POST /_test/references/attach`,
  `sync` and `detach` (body `{ key, role, entries }`) to the fixture app for `references.json`.
  They call the package's own attach, sync and detach, with the access check of a request.

## `cross-db.sh`

```sh
spec/conformance/cross-db.sh
```

1. PHP migrates a new SQLite database and fills it through its API (`php/tests`, filter
   `CrossDbTest::fill`).
2. Rust opens the same file, reads the rows, changes some, and adds its own
   (`cargo test --features native --test cross_db -- --ignored`, with `CABINET_TEST_DATABASE`).
3. PHP opens it again and asserts the whole result (`CrossDbTest::verify`).
4. The same three steps with Rust first: `writes_for_php`, `CrossDbTest::change`, and
   `verifies_what_php_changed`.

Each side uses the environment variable `CABINET_TEST_DATABASE` for the file, and the same fixed app
key as the API fixtures. The files of the entries are on a disk next to the database
(`{dir}/files`), which both packages configure as `local`, so each one reads the bytes that the
other wrote. The script is the only place that knows the order; the tests only know their own half.

Without `CABINET_TEST_DATABASE` the PHP tests are skipped and the Rust tests are `#[ignore]`d, so a
plain `composer test` and `cargo test` stay green.
