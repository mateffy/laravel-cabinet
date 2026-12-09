<p align="center">
  <a href="https://laravel-cabinet.mateffy.org"><img src="https://raw.githubusercontent.com/mateffy/laravel-cabinet/main/website/assets/banner.png" alt="laravel-cabinet: files and folders for Laravel apps" width="100%"></a>
</p>

<h3 align="center">
  <a href="https://laravel-cabinet.mateffy.org">Website</a>
  ·
  <a href="https://laravel-cabinet.mateffy.org/demo/">Live demo</a>
  ·
  <a href="https://laravel-cabinet.mateffy.org/reference/">Reference</a>
  ·
  <a href="spec/SPEC.md">Specification</a>
</h3>

---

**Files and folders for Laravel apps, in PHP and in Rust.** Give each model of your app its own folders. Users upload files, add videos and links, and make subfolders. Each folder accepts only the files that you allow. Models refer to files, such as the cover image of a listing. Files can also come from the storage of your customers, such as SharePoint or Dropbox. React components show all of this in a file browser.

There are two packages with the same features and the same database. An app can move from one package to the other without a change to its data.

## Packages

| Folder | Package | For |
|---|---|---|
| [`php/`](php) | [`mateffy/laravel-cabinet`](https://packagist.org/packages/mateffy/laravel-cabinet) on Packagist | Laravel 12 and 13, PHP 8.3 and later |
| [`rust/`](rust) | [`laravel-cabinet`](https://crates.io/crates/laravel-cabinet) on crates.io | [Laravel Rust](https://laravel.com/rust/docs) 0.2 |
| [`react/`](react) | [`@laravel-cabinet/react`](https://www.npmjs.com/package/@laravel-cabinet/react) on npm | React 19, with either package |
| [`website/`](website) | [laravel-cabinet.mateffy.org](https://laravel-cabinet.mateffy.org) | The website, the reference and the demo |
| [`spec/`](spec) | — | The specification that both packages implement |

## Status

Cabinet 2 is in development. [`spec/SPEC.md`](spec/SPEC.md) describes it. Until the first release:

- `rust/` holds the prototype of the Rust crate, version 0.1.
- `php/` holds PHP cabinet 1 (`capevace/cabinet` 1.0) with its history. Cabinet 2 for PHP builds on it, as `mateffy/laravel-cabinet` 2.0.

PHP cabinet 1 stays available as [`capevace/cabinet`](https://packagist.org/packages/capevace/cabinet).

## Development

| Task | Command |
|---|---|
| Rust tests | `cargo test --workspace --features native` |
| Rust checks | `scripts/check.sh` |
| PHP dependencies | `composer install` |
| PHP tests | `vendor/bin/phpunit` |
| React | `cd react && npm ci && npm test` |
| Website | `cd website && python3 -m http.server` |

Composer reads `composer.json` at the root of this repository. The archives that Composer downloads hold only the PHP package. `.gitattributes` excludes the other folders.

## License

MIT. See [LICENSE.md](LICENSE.md).
