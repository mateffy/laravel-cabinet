<p align="center">
  <a href="https://laravel-cabinet.mateffy.org"><img src="https://raw.githubusercontent.com/mateffy/laravel-cabinet/main/website/assets/banner.png" alt="laravel-cabinet: files and folders for Laravel Rust apps" width="100%"></a>
</p>

<h3 align="center">
  <a href="https://laravel-cabinet.mateffy.org">Website</a>
  ·
  <a href="https://laravel-cabinet.mateffy.org/demo/">Live demo</a>
  ·
  <a href="#setup">Getting started</a>
  ·
  <a href="https://laravel-cabinet.mateffy.org/reference/">Reference</a>
  ·
  <a href="CONCEPT.md">Concept</a>
</h3>

<p align="center">
  <a href="https://github.com/mateffy/laravel-cabinet/actions/workflows/rust.yml"><img src="https://img.shields.io/github/actions/workflow/status/mateffy/laravel-cabinet/rust.yml?branch=main&style=for-the-badge&labelColor=000000&label=build" alt="Build"></a>
  <a href="https://crates.io/crates/laravel-cabinet"><img src="https://img.shields.io/crates/v/laravel-cabinet?style=for-the-badge&labelColor=000000" alt="crates.io"></a>
  <a href="https://www.npmjs.com/package/@laravel-cabinet/react"><img src="https://img.shields.io/npm/v/@laravel-cabinet/react?style=for-the-badge&labelColor=000000&label=react" alt="npm"></a>
  <img src="https://img.shields.io/badge/laravel%20rust-0.2-b8a6ff?style=for-the-badge&labelColor=000000" alt="Laravel Rust 0.2">
</p>

---

**Files and folders for [Laravel Rust](https://laravel.com/rust/docs) apps.** Give each model of your app its own folders. Users upload files, add videos and links, and make subfolders. Each folder accepts only the files that you allow. The React components show the folders in a file browser.

```rust
// Each contact has its own folder at `contacts/{id}`, with the folders Photos, Videos and Logo in it.
contact.files(ContactFolder::Photos).add_upload(&upload).await?;
contact.files(ContactFolder::Videos).add_url("https://youtu.be/aqz-KE-bpKQ").await?;

let logo = contact.files(ContactFolder::Logo).first_url(Variant::Thumb).await?;
```

```tsx
<FileBrowser root={`contacts/${contact.id}`} thumbnail="thumb" />
```

> Status: prototype. The API can change before 1.0. See [CONCEPT.md](CONCEPT.md) for the design and its limits.

## Contents

- [How it works](#how-it-works)
- [Setup](#setup)
- [Folders](#folders)
- [Entries](#entries)
- [Variants](#variants)
- [Sources](#sources)
- [HTTP API](#http-api)
- [React components](#react-components)
- [With laravel-tenants](#with-laravel-tenants)
- [Configuration](#configuration)
- [Commands](#commands)
- [Limits](#limits)
- [Inspiration](#inspiration)
- [Disclaimer](#disclaimer)

## How it works

- **Model folders.** Each model of your app can have a folder, such as `contacts/42` for contact 42. The folder exists when the model exists. You do not create it.
- **Fixed folders** are the folders that you declare in code, such as Photos and Documents. Each fixed folder has rules: the kinds of file it accepts, the sources, the maximum size, and the image sizes. Users cannot rename or delete fixed folders.
- **Dynamic folders** are the folders that users or your code make. You can make them at the top, in a fixed folder, or in a different dynamic folder. A dynamic folder uses the rules of the nearest fixed folder above it. It can make these rules stricter.
- **An entry** is an item in a folder: a file on a disk, a YouTube or Vimeo video, a link, or a model of your app. A link can also point to a different app, such as a `spotify:` URI.
- **One file can be in many folders.** The disk keeps one copy. When the last entry of the file is deleted, cabinet deletes the file from the disk.
- **Variants** are the image sizes of your app, in one enum. A transformer makes them: in your app, with imgproxy, or with Cloudflare Images.
- **The HTTP API** sends data to the React components. It refuses all requests until you register an authorizer.

Cabinet uses three tables: `cabinet_files`, `cabinet_entries` and `cabinet_folders`. Only dynamic folders have a row in `cabinet_folders`.

## Setup

### 1. Add the crate

```sh
cargo add laravel-cabinet --features native
```

The features are `sqlite` (default), `postgres`, `mysql`, `native` (image variants in your binary), `tenants` (laravel-tenants), and `typescript` (writes the TypeScript types).

### 2. Define your variants and folders

```rust
use cabinet::sources::{Disk, Vimeo, YouTube};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Variants)]
pub enum Variant {
    #[variant(cover(320, 320), format = Webp)]
    Thumb,
    #[variant(contain(1280, 1280), format = Webp, quality = 80)]
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, cabinet::Folders)]
pub enum ContactFolder {
    #[folder("photos", accepts = [Image], variants = [Variant::Thumb, Variant::Large])]
    Photos,
    #[folder("documents", label = "Contracts & letters", accepts = [Pdf, Document], max_megabytes = 10)]
    Documents,
    #[folder("videos", accepts = [Video], sources = [Disk, YouTube, Vimeo])]
    Videos,
    #[folder("logo", accepts = [Image], single, variants = [Variant::Thumb])]
    Logo,
}
```

### 3. Give your model a folder

```rust
impl cabinet::HasFolder for Contact {
    type Folders = ContactFolder;
    const BASE: &'static str = "contacts";

    fn folder_key(&self) -> String {
        self.id.to_string()
    }

    fn folder_label(&self) -> String {
        self.name.clone()
    }

    async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
        match key.parse::<i64>() {
            Ok(id) => Contact::find(id).await,
            Err(_) => Ok(None),
        }
    }

    // Optional: lists the contacts' folders in `contacts/`.
    async fn list_for_folder() -> laravel::Result<Vec<Self>> {
        Contact::query().order_by(Contact::name).get().await
    }
}
```

### 4. Register the provider

```rust
use cabinet::sources::{Link, Scheme, Vimeo, YouTube};
use cabinet::transform::Native;
use cabinet::{Action, CabinetServiceProvider, Kind};

.with_providers(|providers| {
    providers.add(
        CabinetServiceProvider::new()
            .variants::<Variant>()
            .model::<Contact>()
            .fixed::<SharedFolder>("shared")
            .source(YouTube)
            .source(Vimeo)
            .source(Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio)))
            .transformer(Native::new())
            .authorize(cabinet::authorize_with(|user: Option<User>, action, target| async move {
                let Some(user) = user else { return Ok(false) };
                Ok(action == Action::View || user.is_admin)
            })),
    );
})
```

Then run `laravel migrate`.

### 5. Add the React components

```sh
npm install @laravel-cabinet/react
```

```tsx
import { CabinetProvider, FileBrowser, createClient } from '@laravel-cabinet/react';
import '@laravel-cabinet/react/styles.css';

const cabinet = createClient();

export default function ContactFiles({ folder }: { folder: string }) {
    return (
        <CabinetProvider client={cabinet}>
            <FileBrowser<'thumb' | 'large'> root={folder} thumbnail="thumb" />
        </CabinetProvider>
    );
}
```

## Folders

```rust
use cabinet::{Folder, HasFolderExt};

let photos = contact.files(ContactFolder::Photos);     // contacts/42/photos, fixed
let visit = photos.create("Site visit").await?;         // dynamic, inside a fixed folder
visit.create("Day 1").await?;                           // dynamic, inside a dynamic folder

let listing = contact.folder().list().await?;           // folders, entries, labels, rules
Folder::parse("reports/2026")?.add_bytes("q1.csv", csv).await?; // folders above are made for you
```

| Kind | Comes from | Users may |
| --- | --- | --- |
| Fixed | `#[derive(cabinet::Folders)]`, for a model or with `.fixed::<F>("shared")` | open it |
| Model | `HasFolder::BASE` and the model's key | open it |
| Dynamic | `create`, or adding to a path that doesn't exist yet | rename, move, delete |

Renaming or moving a dynamic folder moves everything inside it, in one transaction. A dynamic folder takes the rules of the nearest fixed folder above it; `create_with(name, Some(rules))` narrows them.

## Entries

```rust
let folder = contact.files(ContactFolder::Documents);

folder.add_upload(&upload).await?;                      // an UploadedFile from a request
folder.add_bytes("offer.pdf", pdf).await?;
folder.add_url("https://vimeo.com/1084537").await?;     // any URL a source recognizes
folder.add_external::<YouTube>("aqz-KE-bpKQ").await?;
folder.add_record(&contract).await?;                    // a model, with `cabinet::Placeable`

let mut entry = folder.first().await?.unwrap();
entry.rename("Offer 2026.pdf").await?;
entry.move_to(other.path()).await?;                     // checks the rules of the new folder
let copy = entry.copy_to(globex.files(ContactFolder::Documents).path()).await?; // same stored file
let used_in = entry.usages().await?;
entry.delete().await?;                                  // the file goes with its last entry
```

A folder with `single` keeps one entry: adding replaces the old one. A rejected entry returns `Error::Rejected` with the reason, such as "this folder accepts image, not pdf".

When a model is deleted, delete its files in a listener: `contact.folder().clear_recursive().await?`.

## Variants

The variants of your app are one enum. Folders list the variants their images get, and the compiler checks the list. URLs take the enum, not a string:

```rust
entry.url(Variant::Thumb).await?;
contact.files(ContactFolder::Logo).first_url(Variant::Thumb).await?;
```

A transformer makes them:

| Transformer | How | Stores files |
| --- | --- | --- |
| `transform::Native` (feature `native`) | resizes in your binary with the `image` crate; also in WebAssembly | yes, next to the original |
| `transform::Imgproxy::new(url).signed(key, salt)?` | signed imgproxy URLs | no |
| `transform::Cloudflare::new(zone)` | `/cdn-cgi/image/…` URLs | no |
| your own | implement `cabinet::transform::Transformer` | your choice |

Native variants are made on the first request, or ahead of it with `laravel cabinet:variants`. The app doesn't start if a folder uses a variant that isn't registered.

## Sources

| Source | Stores | Kind | Notes |
| --- | --- | --- | --- |
| `Disk` | a file on a disk | from the contents | always registered |
| `YouTube` | the 11-character ID | video | title from oEmbed, no API key |
| `Vimeo` | the numeric ID | video | title and thumbnail from oEmbed |
| `Link` | the URI | link, or the scheme's kind | never fetches; `http`, `https`, and the schemes you allow |
| your own | an ID | your choice | implement `cabinet::sources::Source`; `sources::oembed::fetch` helps |

`Link` stores IDs of other apps without a reachable URL: `spotify:track:4uLU6hMCjMI75M1A2tKUQC`, `spotify://track/…`, or `figma://file/…`. Allow a scheme with `Link::new().scheme(Scheme::new("spotify").kind(Kind::Audio).embed(...))`. A scheme that isn't allowed, such as `javascript:`, is refused.

Folder rules check kinds, not sources: `accepts = [Video]` takes an uploaded MP4 and a YouTube link. Narrow it with `sources = [YouTube]`. Embeds come only from the source's own template, never from user input.

## HTTP API

On by default, under `CABINET_PREFIX` (`/cabinet`), in the `web` middleware group. Every handler is public in `cabinet::http`, so you can set `CABINET_ROUTES=false` and mount them with your own middleware.

| Method | Path | Does |
| --- | --- | --- |
| `GET` | `/folders?path=…&search=…` | lists a folder |
| `POST` | `/folders` | creates a dynamic folder `{ parent, name }` |
| `PATCH` | `/folders` | renames `{ path, name }` or moves `{ path, parent }` |
| `DELETE` | `/folders?path=…` | deletes a dynamic folder |
| `POST` | `/entries` | uploads a file (multipart: `folder`, `file`) |
| `POST` | `/links` | adds a URL `{ folder, url, name? }` |
| `GET` | `/entries/{id}` | the entry, and where else it is used |
| `PATCH` | `/entries/{id}` | renames, moves, or reorders |
| `DELETE` | `/entries/{id}` | deletes |
| `POST` | `/entries/{id}/copies` | puts the entry in another folder too |
| `GET` | `/entries/{id}/content` | the file, inline, with byte ranges |
| `GET` | `/entries/{id}/download` | the file, as a download |
| `GET` | `/entries/{id}/variants/{variant}` | an image variant |

**The API is closed until you allow access.** With the API on and no authorizer, the app doesn't start. `authorize_with` gives your closure the logged-in user, the action (`View`, `Create`, `Update`, `Delete`), and the target (the folder, and the entry). `AllowAll` exists for demos. Files are served inline only for types that can't run scripts; HTML and SVG are sent as plain bytes.

## React components

[`@laravel-cabinet/react`](https://github.com/mateffy/laravel-cabinet/blob/main/react/README.md): `FileBrowser`, `FilePicker`, `FileInput` (for Inertia's `useForm`), `FilePreview`, and the hooks `useFolder`, `useUpload`, and `useSelection`. Theme them with `--cab-*` CSS variables.

## With laravel-tenants

```toml
laravel-cabinet = { version = "0.1", features = ["tenants", "native"] }
```

```rust
laravel::db::migrations!(fn tenant_migrations = "database/tenant_migrations");

providers.add(TenancyServiceProvider::new(cabinet::tenants::with_migrations(tenant_migrations())));
providers.add(CabinetServiceProvider::new().without_migrations() /* … */);
```

Inside a tenant scope, files go to the tenant's directory on `TENANCY_DISK`, and cabinet's tables are in the tenant's database. Deleting a tenant deletes its files.

## Configuration

| Variable | Default | Means |
| --- | --- | --- |
| `CABINET_DISK` | `local` | the disk for files and variants |
| `CABINET_DIRECTORY` | `cabinet` | the directory on the disk |
| `CABINET_CONNECTION` | the default | the database connection of the tables |
| `CABINET_ROUTES` | `true` | registers the HTTP API |
| `CABINET_PREFIX` | `/cabinet` | where the API is |
| `CABINET_MAX_UPLOAD_MEGABYTES` | `100` | the largest upload the API accepts |
| `CABINET_URL_MINUTES` | `60` | how long a temporary URL works |
| `CABINET_DELETE_ORPHANS` | `true` | deletes a stored file with its last entry |

## Commands

| Command | Does |
| --- | --- |
| `cabinet:variants [--variant thumb] [--fresh]` | makes the native variants ahead of the first request |
| `cabinet:refresh` | asks sources again for titles and thumbnails, and updates placed models |
| `cabinet:clean [--dry-run]` | deletes stored files that no entry has |

## Limits

These come from Laravel Rust 0.2:

- Disks are local, S3, and Laravel Cloud only. There is no way to add a driver, such as FTP.
- Visibility is per disk, not per file. Private files use temporary URLs or the API.
- A request can ask for one byte range, not several.
- Queued listeners can't handle `Deleted` events, and bulk deletes skip events. Delete a model's files in a listener that runs at once, and run `cabinet:clean` for what bulk deletes leave.

## Inspiration

laravel-cabinet is a Rust version of the PHP packages [capevace/cabinet](https://github.com/Capevace/cabinet) and [cabinet-ui](https://github.com/Capevace/cabinet-ui). The differences:

- React components, instead of Livewire and Filament components.
- An HTTP API, with one function that controls access.
- Image sizes in an enum. The compiler finds wrong names.
- Thumbnails from your app, from imgproxy, or from Cloudflare Images.

## Disclaimer

laravel-cabinet is an independent project. It is not an official Laravel product. It is not affiliated with or endorsed by Laravel or the Laravel team. "Laravel" is a trademark of Laravel Holdings Inc.

## License

MIT. See [LICENSE.md](LICENSE.md).
