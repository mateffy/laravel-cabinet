# Wave 4 — PHP: a real end-to-end test, and 100% coverage

Result: the end-to-end test passes and is repeatable; line coverage of `php/src` went from
**86.56% (3362/3884)** to **99.95% (3868/3870)**, after removing the dead branches. Two statements
remain, both guards of a PHP-level failure; each has a one-line comment in the code and its reason
below.

Everything below was verified on this machine:

| Command | Result |
| --- | --- |
| `php/tests/e2e/run.sh` (twice) | PASS — 98 checks, 0 failed |
| `composer test` | OK — 438 tests, 2319 assertions, 3 skipped |
| `composer analyse` (phpstan level 5) | OK — no errors |
| `spec/conformance/cross-db.sh` | All cross-db steps passed |
| `/opt/homebrew/opt/php@8.4/bin/php -d pcov.enabled=1 -d pcov.directory=php/src vendor/bin/phpunit --coverage-text` | 99.95% lines (2 lines left) |

The lead's note about the driver: `/opt/homebrew/opt/php@8.4/bin/php` is the one that works. It
runs the suite and PCOV is enabled in its `php.ini`. Two details that belong in the report:

- The suite needs `memory_limit=1G` when PCOV is on (the in-process Rector test boots Rector).
  `phpunit.xml.dist` now sets it, so both `composer test` and the coverage command work without
  extra flags.
- `--path-coverage` is not available: PHPUnit answers "No code coverage driver with path coverage
  support available", because PCOV has no path coverage (only Xdebug does). The command the task
  gave therefore runs as `--coverage-text` without `--path-coverage`.

## 1. The real end-to-end test

- `php/tests/e2e/run.sh` — prepares a temporary work directory, starts `vendor/bin/testbench serve`
  on a free port, waits for `/_test/ping`, runs the scenario with `curl`, kills the server, and
  cleans up. It exits non-zero on the first failed check and prints what failed. `--keep` keeps the
  work directory; `E2E_REPORT=file` also writes the transcript.
- `php/tests/e2e/scenario.php` — the scenario: real HTTP over TCP with `curl`, a real SQLite
  database, and real local storage. 98 checks in the nine steps of the task, plus the storage
  directory at the end:
  1. the listing of a fixed folder: path, kind, label, breadcrumbs, rules, actions;
  2. a user folder, its path, and that it inherits the fixed rules;
  3. a real PNG (135 bytes) and a real PDF (396 bytes) as multipart uploads, with name, kind, mime,
     size, source, folder;
  4. the listing and the entry back: kind, mime, size, content and download URLs, variants, preview;
  5. `/content` and `/download` byte-for-byte against the fixture, and `Range: bytes=0-9` → 206 with
     the slice and `Content-Range`;
  6. a variant made on the first request, the served bytes equal to the file on disk, and the
     dimensions read with `getimagesize`;
  7. rename, move (including a move that the target rules refuse), reorder, duplicate, and a delete
     that takes the file off the disk;
  8. a reference in `EntryDetails.references`, the `restrict` role answering 409, and the release;
  9. the 404, 422 and 403 error paths, including an upload the authorizer refuses.
- `php/tests/e2e/fixtures/` — `photo.png` (64 × 48, one blue square with a yellow block) and
  `offer.pdf` are checked in; `make.php` writes them again when they must change. No GD or
  ImageMagick is needed to run the scenario.
- `php/workbench/` — the fixture app: `Contact` (`contacts/{id}`) with the folders `images`
  (images up to 1 MiB, `thumb` and `card`), `documents` (pdf, document, text) and `avatar` (one
  image); the roles `avatar`, `attachments` and `locked` (`OnDelete::Restrict`); the morph alias
  `contact`; an authorizer that refuses the folder `forbidden`; routes `/_test/ping`,
  `/_test/contacts` and `/_test/references`. The provider sets the database, the disk and the
  morph map from the environment that `run.sh` exports. `php/workbench/routes/web.php` is a
  fixture route file, not a second demo app.
- `run.sh` generates the `testbench.yaml` of the run in its temporary work directory (the two
  providers, the two migration paths). The package's own `testbench.yaml` is untouched.
- CI: added `.github/workflows/php.yml` (the repository had no PHP job). It installs PHP 8.4 with
  PCOV and runs `composer test`, `composer analyse`, `php/tests/e2e/run.sh`, and the coverage
  command. The e2e script found `php` on `PATH` and needs no change for a Linux runner.

## 2. Coverage

- The command: `/opt/homebrew/opt/php@8.4/bin/php -d pcov.enabled=1 -d pcov.directory=php/src
  vendor/bin/phpunit --coverage-text` (with `memory_limit=1G`, now in `phpunit.xml.dist`).
- The before table is the first run of the suite, with the PCOV the lead installed.

| | Before | After |
| --- | --- | --- |
| Lines | 86.56% (3362/3884) | **99.95% (3868/3870)** |
| Methods | 72.46% (521/719) | 99.72% (717/719) |
| Classes | 55.15% (75/136) | 98.53% (134/136) |

Two classes are below 100%: `Credentials` and `Remote`, one line each, the two guards below. The
executable line count fell from 3884 to 3870 because the dead branches were deleted.

The 56 classes that were below 100% before, and their line coverage now (only the two
classes that are still below 100% are shown; the other 54 are at 100%):

| Class | Before | After | Lines still missing |
| --- | --- | --- | --- |
| Cabinet\Connectors\Credentials | 89.74% | 97.44% | 1 |
| Cabinet\Connectors\Remote | 88.01% | 99.68% | 1 |

### The two statements that no test reaches, and why

| File, line | Statement | Why it cannot run in a test |
| --- | --- | --- |
| `php/src/Connectors/Credentials.php:41` | `Misconfigured` when `openssl_encrypt()` returns `false` | A PHP-level failure of a valid AES-256-GCM call with a 12-byte nonce. The line above it in the code says so. |
| `php/src/Connectors/Remote.php:345` | `RemoteFailed` when `fopen('php://temp/maxmemory:…')` fails | A PHP-level failure of a temporary stream. The line above it in the code says so. |

The other nine branches the first report listed as unreachable were deleted instead of left
uncovered, because a branch no caller can reach is noise. The tests did not change behaviour:

- `Console/Sync.php:27-28` — the authentication branch of the `catch`. `Remote::sync()` marks the
  connection itself and returns, so the command's catch only ever sees another failure. A comment
  says so.
- `Folder.php:449` — the `instanceof Placeable` guard of `placeable()`. `Contents::record()` is the
  only way to set the property, and it already requires `Placeable`. The method now carries the
  invariant in a `@var` assertion and a comment.
- `Remote.php:336` — the null-connection guard of `store()`. `store()` now takes the connection
  from `copy()`, which checked it, so the type system carries it.
- `Console/Upgrade.php:233` — the root-path guard of `folderRows()`. `FolderPath::child()`
  sanitizes every name to at least `_`, so a resolved directory path is never the root.
- `Console/Upgrade.php:634` — the missing-entry guard of `apply()`. The row was just written; it is
  `findOrFail` now.
- `Connectors/Graph.php:318` — the no-colon branch of `parseId()`. All four callers check for the
  colon. It is `explode(':', $id, 2)` now.
- `Structure.php:132` — the fall-through of `modelLabel()`. A `model` path is always one segment
  below its mount. The method is one expression now.

`Folder.php:459` (the morph-alias guard of `addRecordItem()`) was **kept**, not deleted: it is
reachable. When the morph map is not enforced (`Relation::requireMorphMap(false)`) and the model is
not in it, `getMorphClass()` returns the class name and the guard is the one that refuses the
record. `FolderEdgesTest::adding_a_record_of_a_model_without_a_morph_alias_is_refused` covers it.

No `@codeCoverageIgnore` was added, no exclude was added to `phpunit.xml.dist`, and no test calls a
method only to mark it visited. Every new test asserts behaviour.

### The tests that closed the gaps

| File | What it covers |
| --- | --- |
| `php/tests/Feature/ConnectorEdgesTest.php` | Google feeds, search, oEmbed-style sign-in, thumbnails, change-feed pages; Graph feeds, search, deltas, thumbnails, error paths; Dropbox sign-in, pages, thumbnails; the cloud connector's error text |
| `php/tests/Feature/RemoteEdgesTest.php` | The listing of a connector without search, `use`, `copy`, `copyToCabinet`, `detach` and `sync` failure paths, with a small in-memory connector |
| `php/tests/Feature/FilesystemConnectorsTest.php` | FTP, SFTP, S3 and WebDAV builds, the config helpers, missing packages, a disk that is not a `FilesystemAdapter`, and the listing/stat/read failure paths |
| `php/tests/Feature/UpgradeEdgesTest.php`, `UpgradeMoreEdgesTest.php` | The empty database, the underscore table names, broken directories, skipped references, duplicates, sizes, moves that cannot finish |
| `php/tests/Feature/FolderEdgesTest.php` | Folder relocation conflicts, `clear`, `clearRecursive`, uploads, records, variant URLs, variants made again |
| `php/tests/Feature/CabinetEdgesTest.php` | The registry's problems: invalid names, duplicates, unknown variants and sources, two models on one base |
| `php/tests/Feature/MiscEdgesTest.php` | Previews, the schedule, the transformer choices, the boot check, `Structure` |
| `php/tests/Feature/ModelEdgesTest.php` | Connection state, URL fallbacks, duplicate rollback, records without a model |
| `php/tests/Feature/ControllerEdgesTest.php` | Download/variant 404s, the callback of another connector, actions, the sync job, references |
| `php/tests/Feature/FinalEdgesTest.php`, `LastEdgesTest.php` | The last branches: folder-ID caches, copy limits, empty files, release policies, in-memory disks that refuse writes or moves, a write that fails the entry save, and more |
| `php/tests/Unit/UrlTest.php` | The WHATWG URL parser |
| `php/tests/Unit/SmallDefaultsTest.php`, `SmallBuildersTest.php` | Folder defaults, rules, disk/record sources, action builders, schemes, formats, variant attributes, transformers, credentials |
| `php/tests/Unit/RectorRulesTest.php` | The two upgrade rules, run in the test process (the other `RectorTest` runs `vendor/bin/rector`, so PCOV cannot see it) |

## 3. Bugs the tests found (fixed in `php/src`)

- `Cabinet\Connectors\Files\Sftp::build()` checked `League\Flysystem\Sftp\SftpAdapter`, which does
  not exist: with the SFTP package installed, the connector still said the package was missing.
  The class is `League\Flysystem\PhpseclibV3\SftpAdapter`. Fixed.
- `Cabinet\Connectors\Dropbox::stat()` checked for a 409 after `postJson()`, but `send()` throws on
  any failed response first, so a 409 became a 502 `RemoteFailed` and a deleted Dropbox file never
  read as missing. `stat()` now sends the request itself and treats a 409 whose `error_summary`
  contains `not_found` as missing. Fixed.

## 4. Changes

- Package source: `php/src/Connectors/Files/Sftp.php`, `php/src/Connectors/Dropbox.php` (the two
  bugs), and nothing else.
- Root `composer.json` (dev dependencies only): added `league/flysystem-aws-s3-v3`,
  `league/flysystem-ftp` and `league/flysystem-sftp-v3`, so the three `build()` bodies of the
  file-system connectors run in tests. The interface for the end user does not change.
- `phpunit.xml.dist`: `memory_limit=1G` (coverage with PCOV and the Rector test).
- `testbench.yaml`: unchanged. `spec/SPEC.md`, `rust/`, `react/` and `website/`: untouched.
- `spec/notes/php.md`: appended a section about the end-to-end test and the coverage.

## 5. What is still open

- The two lines in the table above cannot be reached by a test: each is a guard of a PHP-level
  failure, and each has a one-line comment in the code that says so. That is the whole of the
  remaining 0.05%.
- `--path-coverage` cannot be measured with PCOV. Xdebug would be needed for it.
- The `cross-db.sh` run takes about five minutes because it builds and runs Rust; it passes.
