<p align="center">
  <a href="https://laravel-cabinet.mateffy.org"><img src="https://raw.githubusercontent.com/mateffy/laravel-cabinet/main/website/assets/banner.png" alt="laravel-cabinet: files and folders for Laravel Rust apps" width="100%"></a>
</p>

<h3 align="center">
  <a href="https://laravel-cabinet.mateffy.org">Website</a>
  ·
  <a href="https://laravel-cabinet.mateffy.org/demo/">Live demo</a>
  ·
  <a href="#install">Install</a>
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

`laravel-cabinet` adds files and folders to a [Laravel Rust](https://laravel.com/rust/docs) app:

- Each model has a folder of its own, at `{BASE}/{key}`, with fixed folders that you declare in code.
- Users add folders anywhere inside a model folder, also inside fixed folders.
- A folder holds entries. An entry is a file from a browser or the disk, a link, a video on YouTube or Vimeo, or a model of your app.
- Files can also come from a system of your customers, such as SharePoint or Dropbox. These files are mounts.
- Folders have rules: the kinds, the sources, and the size of the files that they accept.
- Models refer to entries in roles, such as the cover or the gallery of a listing.
- Image variants, such as a thumbnail, come from one enum.
- An HTTP API serves the React components of `@laravel-cabinet/react`.

Version 0.2 uses the same database tables, the same disk layout, and the same HTTP API as the PHP
package [`mateffy/laravel-cabinet`](https://packagist.org/packages/mateffy/laravel-cabinet) 2.0.
An app can move from one package to the other on the same database and the same disk.
[`spec/SPEC.md`](../spec/SPEC.md) is the shared specification, and [CONCEPT.md](CONCEPT.md)
explains the design.

> Status: prototype. The API can change before 1.0.

## Contents

- [Install](#install)
- [Quick start](#quick-start)
- [Folders](#folders)
- [Entries](#entries)
- [Sources](#sources)
- [Records](#records)
- [References](#references)
- [Variants and transformers](#variants-and-transformers)
- [Server actions](#server-actions)
- [Events](#events)
- [The HTTP API](#the-http-api)
- [React components](#react-components)
- [With laravel-tenants](#with-laravel-tenants)
- [Connectors](#connectors)
- [Configuration](#configuration)
- [Commands](#commands)
- [Escape hatches](#escape-hatches)
- [Limits](#limits)
- [Links](#links)

## Install

1. Add the crate:

   ```sh
   cargo add laravel-cabinet --features native
   ```

2. Turn on the features that your app needs. The default feature is `sqlite`:

| Feature | Default | Does |
| --- | --- | --- |
| `sqlite` | yes | The SQLite driver. |
| `postgres` | no | The PostgreSQL driver. |
| `mysql` | no | The MySQL and MariaDB driver. |
| `native` | no | Makes image variants in your binary with the `image` crate. |
| `filesystem` | no | Adds the connectors `sftp`, `ftp`, `webdav`, and `s3`. |
| `tenants` | no | Gives each tenant its own files and tables, with [laravel-tenants](https://laravel-tenants.mateffy.org). |
| `typescript` | no | Writes the TypeScript types of the API when the tests run. |

Turn on at least one database feature. The crate does not compile without one.

## Quick start

The five steps that follow give a contact model a file browser. Each step shows the Rust code and
the React code that uses it.

### 1. Declare the image variants

Declare the variants of the app in one enum:

```rust
use cabinet::{Folders, HasFolder, Variants};

/// The image variants of the app, defined once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Variants)]
pub enum Variant {
    #[variant(cover(320, 320), format = Webp)]
    Thumb,
    #[variant(contain(1280, 1280), format = Webp)]
    Large,
}
```

The name of a variant in URLs and in the database is its name in snake case: `thumb` and `large`.
The React components use these names, such as the `thumbnail` prop of a file browser.

### 2. Declare the fixed folders

Declare the fixed folders of the model in a second enum:

```rust
use cabinet::sources::{Disk, Vimeo, YouTube};

/// The fixed folders of every contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Folders)]
pub enum ContactFolder {
    #[folder("photos", accepts = [Image], variants = [Variant::Thumb, Variant::Large])]
    Photos,
    #[folder("documents", accepts = [Pdf, Document, Spreadsheet, Text], max_megabytes = 10)]
    Documents,
    #[folder("videos", accepts = [Video], sources = [Disk, YouTube, Vimeo])]
    Videos,
    #[folder("logo", accepts = [Image], single, variants = [Variant::Thumb])]
    Logo,
}
```

Each fixed folder has these options:

| Option | Meaning |
| --- | --- |
| `label` | The name that the browser shows. The default is the name in the path, with a capital first letter. |
| `accepts` | The kinds that the folder accepts. Empty means all kinds. |
| `sources` | The sources that the folder accepts, by type. Empty means all sources. |
| `max_megabytes` | The largest file. |
| `single` | The folder holds one entry. A new entry replaces the old entries. |
| `variants` | The variants that images in this folder get. |
| `disk` | The disk for new files in this folder, instead of `CABINET_DISK`. |
| `validate` | A function that does a check of your own. |

The kinds are `image`, `video`, `audio`, `pdf`, `document`, `spreadsheet`, `presentation`,
`archive`, `text`, `link`, `record`, and `other`.

### 3. Give the model a folder

The folder of a model comes from its key. Give the model the trait `HasFolder`:

```rust
impl HasFolder for Contact {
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

The folder of contact 42 is `contacts/42`. Its fixed folders are `contacts/42/photos`,
`contacts/42/documents`, `contacts/42/videos`, and `contacts/42/logo`.

`contact.folder().path()` gives the string `contacts/42`. The example app sends this string to
the React page as the `folder` prop. The `FileBrowser` in step 5 uses it as its `root`.

### 4. Register the provider

Register the enum, the model, the sources, the transformer, and the authorizer in
`src/app.rs`:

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
                Ok(match target.folder.segments().next() {
                    Some("contacts") => action == Action::View || user.is_admin,
                    _ => action == Action::View,
                })
            })),
    );
})
```

The snippet leaves out the demo parts of the example app: the Wasm provider, the seeder, and the
`AllowAll` authorizer of the public demo. The provider adds the tables to the app's migrations, so
run the migration after this step:

```sh
laravel migrate
```

The provider checks the configuration at boot. A missing authorizer, an unregistered variant, or
an unregistered source stops the app with a message. [CONCEPT.md](CONCEPT.md) lists every check.

### 5. Add the React components

1. Install the package:

   ```sh
   npm install @laravel-cabinet/react
   ```

2. Put a `CabinetProvider` around the page and show a `FileBrowser`:

   ```tsx
   import { CabinetProvider, FileBrowser, createClient } from '@laravel-cabinet/react';
   import '@laravel-cabinet/react/styles.css';

   const cabinet = createClient();

   export default function ContactFiles({ folder }: { folder: string }) {
       return (
           <CabinetProvider client={cabinet}>
               <FileBrowser<'thumb' | 'large'> root={folder} thumbnail="thumb" height={620} />
           </CabinetProvider>
       );
   }
   ```

3. Send the folder path from Rust to the page. This handler is from the example app:

   ```rust
   use cabinet::HasFolderExt;
   use laravel::inertia::{self, Page, props};

   pub async fn show(contact: Contact) -> laravel::Result<Page> {
       let folder = contact.folder().path().to_string();
       Ok(inertia::render("Contact", props! { contact, folder }))
   }
   ```

Open the page. The browser shows the folder of the contact: the fixed folders Photos, Documents,
Videos, and Logo, the user folders that users add, and the entries. Users upload files, add links,
create folders, and drag items.

The data of the browser comes from the HTTP API, which returns one `Listing`:

| React value | Rust part |
| --- | --- |
| `FileBrowser.root` | the page prop `folder`, from `contact.folder().path()` |
| `Listing.entries` | `EntryData`, from `Entry::data()` |
| `Listing.actions` | `ActionInfo`, from the registered `ServerAction`s |
| `Listing.rules` | `Rules`, from `Folder::rules()` |
| the `thumbnail` prop of a browser | a value of the `Variant` enum |

## Folders

A folder is a path, such as `contacts/42/photos`. Paths compare by bytes, so `Photos` and `photos`
are two folders. A path has at most 512 bytes, and a segment has at most 255 bytes. A segment that
starts with `@` is reserved for feeds. Users and code cannot make such a folder.

| Kind | Comes from | Users can rename, move, delete |
| --- | --- | --- |
| Structure | a parent of a declared path, such as `contacts` | no |
| Model | `HasFolder::BASE` and the model key | no |
| Fixed | a `Folders` enum, for a model or with `.fixed::<F>("shared")` | no |
| User | `create`, or an add to a path that does not exist yet | yes |
| Mount | a connection's `mount` | no |
| Feed | a virtual folder of a mount, such as `connections/marketing/@recent` | no |

The JSON value of a user folder's kind is `dynamic`. The other kinds are `structure`, `model`,
`fixed`, `mount`, and `feed`.

A folder from code holds no database row. The browser shows it because the registry knows it.
Example: the root shows the folder `contacts` because a model type declares the base `contacts`,
and it shows `shared` because the app registers fixed folders at that path.

```rust
use cabinet::{Folder, HasFolderExt};

let photos = contact.files(ContactFolder::Photos);   // contacts/42/photos, fixed
let visit = photos.create("Site visit").await?;       // a user folder inside a fixed folder
visit.create("Day 1").await?;                         // a user folder inside a user folder

let listing = contact.folder().list().await?;         // folders, entries, labels, rules
Folder::parse("reports/2026")?.add_bytes("q1.csv", csv).await?; // the user folders above are made for you
```

A user folder takes the rules of the nearest fixed folder at or above it. It can make the rules
stricter, but not weaker. `create_with` gives a user folder its own rules:

```rust
use cabinet::{Kind, Rules};

let pdfs = visit.create_with("PDFs only", Some(Rules::new().accepts([Kind::Pdf]))).await?;
```

The rules are the rules of the nearest fixed folder, narrowed by each user folder below it:

| Rule | Narrowing |
| --- | --- |
| `accepts`, `sources` | The common items when the two lists are not empty, else the list that is not empty. |
| `max_bytes` | The smaller value. |
| `single` | `true` when one of the two is `true`. |
| `variants` | The value of the parent. A user folder cannot add variants. |

`folder.rules()` gives the rules after the narrowing. `folder.check(kind, source, size)` does a
check without adding anything. A folder that refuses an entry gives one of these messages:

- `this folder accepts image, not pdf`
- `this folder accepts entries from youtube, not from vimeo`
- `this folder accepts files of up to 10.0 MB, and this file has 31.5 MB`

Renaming or moving a user folder moves everything inside it, in one transaction:

```rust
let mut trip = photos.create("Site visit").await?;
trip.rename("Visit").await?;                                    // the contents move with it
trip.move_to(Folder::parse("archive")?.path()).await?;          // the rules of the new place run
trip.delete().await?;                                           // the folder and its contents
contact.folder().clear_recursive().await?;                      // a model's folder, such as in a listener
```

`clear_recursive` deletes every entry in the model folder and below it. Use it in a listener when
a model is deleted.

The React browser shows `Listing.folders` as `FolderInfo`. `editable` is `false` for structure,
model, fixed, mount, and feed folders, so users cannot rename, move, or delete them. The hook
`useFolder` gives the listing to your own components:

```tsx
import { useFolder } from '@laravel-cabinet/react';

export function Subfolders({ path }: { path: string }) {
    const { listing } = useFolder(path);
    return <ul>{listing?.folders.map((folder) => <li key={folder.path}>{folder.label}</li>)}</ul>;
}
```

## Entries

An entry is one item in one folder. An entry has one home folder, and it owns its bytes. Two
entries never share a file.

```rust
use cabinet::sources::YouTube;
use cabinet::{Contents, Entry, HasFolderExt};

let folder = contact.files(ContactFolder::Documents);

folder.add_upload(&upload).await?;                       // an UploadedFile from a request
folder.add_bytes("offer.pdf", pdf).await?;
folder.add_url("https://vimeo.com/1084537").await?;      // any URL that a source recognizes
folder.add_external::<YouTube>("aqz-KE-bpKQ").await?;    // an item ID, given directly
folder.add_record(&contract).await?;                     // a model with `cabinet::Placeable`

let mut offer = Entry::find_or_fail(&id).await?;
offer.rename("Offer 2026.pdf").await?;
offer.move_to(globex.files(ContactFolder::Documents).path()).await?; // the new folder's rules run
offer.reposition(0).await?;
let copy = offer.duplicate_to(globex.files(ContactFolder::Documents).path()).await?;
let used_by = offer.references().await?;                 // where models use the entry
offer.delete().await?;                                   // the original and the variants go too
```

`add` gives the new entry and the entries that a `single` folder dropped:

```rust
let bytes: Vec<u8> = std::fs::read("offer.pdf")?;
let added = folder.add(Contents::Bytes {
    name: "offer.pdf".into(),
    bytes,
}).await?;
added.entry;      // the new entry
added.replaced;   // the IDs of the entries that the folder dropped
```

Read an entry:

```rust
let url = offer.url(Variant::Thumb).await?;         // a variant URL, or None for an image-less entry
let original = offer.url_original().await?;         // the file, or the item's page
let download = offer.download_url().await?;         // an attachment URL, for an entry with bytes
let info = offer.info();                            // title, author, thumbnail, duration, url
let preview = offer.preview().await?;               // how the browser shows it
let data = offer.data().await?;                     // the JSON of the HTTP API
```

The original goes to `{CABINET_DIRECTORY}/{entry id}/original.{ext}` on the disk. A variant goes
to `{CABINET_DIRECTORY}/{entry id}/{variant}.{ext}`. The path of the original is stored in the row, so the crate can
read another layout. `Entry::data()` returns `EntryData`, the same JSON that the React components
read:

| `EntryData` field | Comes from |
| --- | --- |
| `url`, `download_url`, `variants` | `Entry::url_original`, `Entry::download_url`, `Entry::url` |
| `preview` | the source's `preview`, or the kind for a file |
| `info` | `ExternalInfo` from the source's `resolve` |
| `sync` | the remote state of the entry (`pending`, `ready`, `missing`, `failed`) |
| `extra` | `.extra(...)` on the provider, for the app's own fields |

The `EntryData` of `entry.data()` is the value that the React components take. `FilePreview`
shows one entry:

```tsx
import { FilePreview, type EntryData } from '@laravel-cabinet/react';

export function Offer({ entry }: { entry: EntryData }) {
    return <FilePreview entry={entry} />;
}
```

## Sources

A source turns a URL into an item ID, finds what it can about the item, and says how to show it.
A source stores no bytes. These five sources are registered by default:

| Source | Accepts | Kind |
| --- | --- | --- |
| `disk` | uploads, and bytes from code | from the file |
| `link` | `http`, `https`, and the schemes that you allow | `link`, or the kind of the scheme |
| `youtube` | `youtube.com/watch?v=`, `youtu.be/`, `/shorts/`, `/embed/`, `/live/` | `video` |
| `vimeo` | `vimeo.com/{id}`, `player.vimeo.com/video/{id}` | `video` |
| `record` | records from code | `record` |

A URL goes to the first source that recognizes it, with `link` last. A folder rule can limit the
sources, such as `sources = [Disk, YouTube]`.

`link` stores an ID of another app without a reachable URL, such as `spotify:track:4uLU6hMCjMI75M1A2tKUQC`.
Allow a scheme, and give it a kind and an embed:

```rust
use cabinet::sources::{Link, Scheme};
use cabinet::{CabinetServiceProvider, Kind};

CabinetServiceProvider::new().source(
    Link::new().scheme(
        Scheme::new("spotify").kind(Kind::Audio).embed(|uri| {
            let id = uri.rsplit([':', '/']).next()?;
            Some(format!("https://open.spotify.com/embed/track/{id}"))
        }),
    ),
)
```

`link` never fetches the URL. That keeps the server from being used to reach internal addresses.
A scheme that you do not allow, such as `javascript:`, is refused. An embed comes from the
source's own template, never from user input, and its URL must start with `https://`.

A source of your own implements `cabinet::sources::Source` and gives `NAME`, `kind`, and `preview`.
It can also give `parse`, `is_valid_id`, and `resolve`. Register it with
`.source(MySource)`. The function `cabinet::sources::oembed::fetch(endpoint, url)` asks an oEmbed
endpoint for the title, the author, and the thumbnail.

The source's `preview` becomes `EntryData.preview`, and `resolve` fills `EntryData.info`. The
React `FilePreview` uses the two.

## Records

A record is a model of the app in a folder. The model gives a type, a key, a title, and a URL:

```rust
use cabinet::Placeable;

impl Placeable for Contract {
    const TYPE: &'static str = "contract";

    fn record_key(&self) -> String {
        self.id.to_string()
    }

    fn record_title(&self) -> String {
        self.title.clone()
    }

    fn record_url(&self) -> Option<String> {
        Some(format!("/contracts/{}", self.id))
    }

    async fn find_record(key: &str) -> laravel::Result<Option<Self>> {
        Ok(Contract::find(key.parse::<i64>()?).await?)
    }
}

folder.add_record(&contract).await?;
```

Register the type with `.record::<Contract>()`. The entry stores the title and the URL in
`metadata.info`. The command `cabinet:refresh` updates them. The same type and key serve
references, so a model can be an entry and a model with roles at the same time.

The browser shows the record as `EntryData` with `kind` `record` and `info.url` from
`record_url`. The React details panel uses `info.url` for the link.

## References

A reference says: the model `{model_type, model_key}` uses the entry in the role `{role}` at the
position `{position}`. The entry stays in its home folder. Many references can point to one entry.

Declare the roles of a model in one enum:

```rust
use cabinet::{HasReferences, HasReferencesExt, Placeable, References};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, References)]
pub enum ListingRef {
    #[reference("cover", one, accepts = [Image])]
    Cover,
    #[reference("gallery", accepts = [Image, Video], max = 20)]
    Gallery,
    #[reference("contract", one, accepts = [Pdf], on_delete = Restrict)]
    Contract,
}

impl Placeable for Listing {
    const TYPE: &'static str = "listing";
    // `record_key`, `record_title`, `record_url`, and `find_record`, as under Records.
}

impl HasReferences for Listing {
    type References = ListingRef;
}
```

| Option | Meaning |
| --- | --- |
| `one` / `many` | One entry, or an ordered list. The default is `many`. |
| `accepts`, `sources`, `max_megabytes` | As in folder rules. |
| `max` | The most entries, for a list. |
| `on_delete` | `Detach` (the default): deleting the entry removes the reference. `Restrict`: deleting the entry is refused. |

Register the model with `.references::<Listing>()`. This also registers the record. The app does
not start when a role accepts a source that is not registered.

Use the roles:

```rust
let listing = Listing { id: 7 };
let cover = listing.references(ListingRef::Cover);
cover.attach(&entry).await?;                          // replaces the entry of a `one` role
let url = cover.first_url(Variant::Thumb).await?;

let gallery = listing.references(ListingRef::Gallery);
gallery.attach(&entry).await?;                        // adds the entry at the end
gallery.sync(&[a.id.clone(), b.id.clone()]).await?;   // exactly these entries, in this order
gallery.ids().await?;                                 // the entry IDs, in order
gallery.entries().await?;                             // the entries, in order
gallery.detach(&entry).await?;                        // removes the reference
```

- `attach` on a `one` role replaces the entry that was there. `attach` on a list adds the entry at
  the end. An entry that is in the role already stays where it is.
- `sync` makes the role hold exactly these entries, in this order. An unknown entry ID gives a 404
  `no entry `{id}`` before anything changes.
- Each `attach` and `sync` checks the rules for the entries that are new in the role. A failure is
  a 422 with the folder messages. Too many entries gives `the role cover holds one entry` or
  `the role gallery holds at most 20 entries`.

The React `FileInput` collects entries and sends their IDs in hidden inputs:

```tsx
<FileInput name="gallery" label="Gallery" value={gallery} onChange={setGallery} accept={['image', 'video']} max={20} />
```

The `value` is `EntryData[]`. The hidden inputs hold the entry IDs. Read them and sync the role:

```rust
#[laravel::input]
pub struct GalleryForm {
    #[serde(default)]
    gallery: Vec<String>,
}

let form: GalleryForm = request.parse()?;
listing.references(ListingRef::Gallery).sync_for(&request, &form.gallery).await?;
```

`sync_for` and `attach_for` also make sure that the request may view the home folder of each entry.
The React `FilePicker` returns entries in the same way.

Where is an entry used? `entry.references().await?` gives the references. The HTTP API returns them
as `ReferenceData` in `EntryDetails.references`, and the React details panel shows them.

A `restrict` reference blocks the deletion of the entry with a 409:
`this entry is used by {title} as {role}`. `{title}` is the record title, or `{model_type} {model_key}`
when the model has no title. A reference of a model that `find_record` no longer finds does not
block. Deleting a model removes its references: call `model.references_clear().await?`, and run
`cabinet:clean` for models that bulk deletes left behind.

## Variants and transformers

The variants of the app are one enum, registered with `.variants::<Variant>()`. A URL takes the
enum, not a string, so the compiler finds a wrong name:

```rust
let url = entry.url(Variant::Thumb).await?;
let logo = contact.files(ContactFolder::Logo).first_url(Variant::Thumb).await?;
```

A variant has one size:

| Size | Result |
| --- | --- |
| `original` | The original size. |
| `cover(w, h)` | Exactly `w × h`. The image scales to cover the box, then cabinet crops the center. |
| `contain(w, h)` | The image fits in `w × h` and keeps its aspect ratio. |
| `fill(w, h)` | Exactly `w × h`. The image stretches. |
| `width(w)` | Width `w`. The height keeps the aspect ratio. |
| `height(h)` | Height `h`. The width keeps the aspect ratio. |

A variant is never larger than the original, except `cover` and `fill`. The default quality is 82.
A variant can also give `format = Webp | Jpeg | Png | Avif`, `quality = 1..=100`, and
`name = "…"` for another name in URLs.

A transformer makes the variants:

| Transformer | Does | Stores files |
| --- | --- | --- |
| `transform::Native` (feature `native`) | Resizes in your binary with the `image` crate. Also works in WebAssembly. | yes, next to the original |
| `transform::Imgproxy::new(url).signed(key, salt)?` | Gives a signed imgproxy URL. | no |
| `transform::Cloudflare::new(zone)` | Gives a `/cdn-cgi/image/…` URL. | no |
| Your own | Implements `cabinet::transform::Transformer`. | your choice |

Without a registered transformer, cabinet uses imgproxy when `CABINET_IMGPROXY_URL` is set,
Cloudflare when `CABINET_CLOUDFLARE_ZONE` is set, and else `Native` when the crate is built with
the `native` feature.

The native transformer makes a variant on the first request, or ahead of time:

```sh
laravel cabinet:variants
```

The app does not start when a folder uses a variant that is not registered. The React components
show a variant when the tile asks for its name:

```tsx
<FileBrowser<'thumb' | 'large'> root={folder} thumbnail="thumb" />
```

The `thumbnail` prop is a variant name from the enum. `EntryData.variants` holds a URL for each
variant of the entry, by name.

## Server actions

A server action runs on the server and shows in the browser's context menu:

```rust
use cabinet::actions::{ActionInput, ActionResult, ServerAction};
use cabinet::{CabinetServiceProvider, Kind};

CabinetServiceProvider::new().action(
    ServerAction::new("send-to-client", "Send to client")
        .icon("send")
        .kinds([Kind::Pdf])
        .many()
        .input(ActionInput::text("note", "Note"))
        .handle(|run| async move {
            for entry in &run.entries {
                tracing::info!(entry = %entry.id, note = run.input_str("note"));
            }
            Ok(ActionResult::new().message("Sent"))
        }),
)
```

| Method | Meaning |
| --- | --- |
| `new(name, label)` | The unique name, such as `send-to-client`, and the label in the menu. |
| `icon(name)` | A name from the React icon set, or a URL. |
| `kinds`, `sources`, `folders` | Where the action shows. Empty means everywhere. `folders` are path prefixes. |
| `many` | The action works on a selection of several entries. |
| `confirm(question)` | A question before the action runs. |
| `danger` | Shows the action in red. |
| `input(ActionInput::…)` | A field to ask for first: `text`, `textarea`, `select`, or `folder`. |
| `handle(closure)` | Runs with the entries and the input. |
| `handle_as::<User, _, _>(closure)` | Runs with the logged-in user, the entries, and the input. |

Before the handler runs, the authorizer gets `Action::Run(name)`. The handler gives an
`ActionResult`: `message`, `refresh`, `download_url`, `redirect_url`, and `entries`.

The built-in actions are `download`, `rename`, `move`, `duplicate`, `delete`, `copy-to-cabinet`,
`refresh`, and `detach`. Remove one with `.without_action("delete")`. Replace one with an action
of the same name.

The React menu shows each action from `Listing.actions`, which holds one `ActionInfo` for each
registered action. The `confirm`, `danger`, and `input` fields become the dialog in the browser.
`ActionResult` becomes the message, the reload, the download, or the opened URL.

## Events

After an operation, the crate sends a Laravel event. Listen to it with `#[listener]`. Add
`(queued)`, as in `#[listener(queued)]`, to run the listener on the queue:

```rust
use cabinet::events::Added;
use laravel::event::{Event, listener};

#[listener]
pub async fn log_upload(event: Event<Added>) {
    tracing::info!(entry = %event.entry.id, "added to cabinet");
}
```

| Event | When | Fields |
| --- | --- | --- |
| `Adding` | Before an upload, link, record, or remote entry is saved. | `folder`, `name`, `kind`, `source`, `size`, `mime`, `app` |
| `Added` | After | `entry` |
| `Updating` | Before a rename, move, or reorder. | `entry`, `name`, `folder`, `position` |
| `Updated` | After | `entry` |
| `Deleting` | Before a delete. | `entry` |
| `Deleted` | After | `entry` |
| `Duplicated` | After a duplicate. | `original`, `duplicate` |
| `FolderCreated`, `FolderUpdated`, `FolderDeleted` | After a folder changes. | `path`, or `from` and `path` |
| `Referencing` | Before an attach or a sync. | `entry`, `model_type`, `model_key`, `role` |
| `Referenced`, `Unreferenced` | After | `reference` |
| `VariantMade` | After a variant is stored. | `entry_id`, `variant`, `path` |
| `RemoteSynced` | After a remote entry changes. | `entry`, `change` (`updated`, `missing`, `detached`, `deleted`) |
| `ConnectionCreated`, `ConnectionFailed`, `ConnectionDeleted` | After a connection changes. | `connection`, and `error` for `ConnectionFailed` |

The before-events are hooks on the provider. A hook can refuse the operation with `cabinet::reject`,
which the HTTP API answers with a 422, and some hooks can change it:

```rust
CabinetServiceProvider::new().before_adding(|mut adding| async move {
    if adding.name.ends_with(".exe") {
        return Err(cabinet::reject("programs are not allowed"));
    }
    adding.name = adding.name.to_lowercase();
    Ok(adding)
})
```

The hooks are `before_adding`, `before_updating`, `before_deleting`, and `before_referencing`.
`Adding` can change the name, the folder, and `metadata.app`. `Updating` can change the name and
the folder.

## The HTTP API

The routes are under `CABINET_PREFIX` (default `/cabinet`), in the `web` middleware group:

| Method and path | Does |
| --- | --- |
| `GET /folders?path=…&search=…&cursor=…` | Lists a folder. |
| `POST /folders` | Makes a user folder: `{ parent, name }`. |
| `PATCH /folders` | Renames `{ path, name }` or moves `{ path, parent }`. |
| `DELETE /folders` | Deletes a user folder and everything in it. |
| `POST /entries` | Uploads a file (multipart: `folder`, `file`). |
| `POST /links` | Adds a link: `{ folder, url, name? }`. |
| `POST /remote-entries` | Makes an entry of a remote file: `{ connection, item, folder? }`. |
| `GET /entries/{id}` | Gives the entry and its references. |
| `PATCH /entries/{id}` | Renames, moves, or reorders: `{ name }`, `{ folder }`, `{ to_root: true }`, or `{ position }`. |
| `DELETE /entries/{id}` | Deletes the entry. |
| `POST /entries/{id}/duplicates` | Duplicates the entry. |
| `GET /entries/{id}/content` | Gives the file inline. |
| `GET /entries/{id}/download` | Gives the file as an attachment. |
| `GET /entries/{id}/variants/{variant}` | Gives the variant, or a redirect to it. |
| `POST /actions/{action}` | Runs a server action: `{ entries, input }`. |
| `GET /connectors` | Lists the connectors and their connect fields. |
| `GET /connections` | Lists the connections. |
| `POST /connections` | Makes a connection. |
| `PATCH /connections/{id}` | Changes a connection: `{ name?, rules?, policy? }`. |
| `DELETE /connections/{id}` | Removes a connection: `{ delete_entries? }`. |
| `POST /connections/{id}/sync` | Syncs one connection. |
| `GET /connections/{id}/thumbnails/{item}` | Gives a remote thumbnail. |
| `GET /connections/connect/{connector}` | Sends the user to an OAuth provider. |
| `GET /connections/callback/{connector}` | Stores the connection after OAuth. |

The API is closed until you register an authorizer. With the routes on and no authorizer, the app
does not start. Each request asks the authorizer with an action and a target:

- `View`, `Create`, `Update`, `Delete`, `Manage` (connections), and `Run(name)` (server actions).
- The target has the folder, and the entry, the connection, or the action name when there is one.

A refusal is a 403 `this action is not allowed`. A rule failure is a 422. A `restrict` reference is
a 409. An unknown entry is a 404 `no entry `{id}``.

Files are served inline only for types that cannot run scripts. HTML and SVG are sent as
`application/octet-stream`.

Every handler is public. Set `CABINET_ROUTES=false` and mount the routes with your own middleware:

```rust
route.middleware(Authenticate).group(|route| {
    cabinet::http::routes(route, "/files", 100);
});
```

## React components

[`@laravel-cabinet/react`](https://github.com/mateffy/laravel-cabinet/blob/main/react/README.md)
works with this crate:

| Component | Shows |
| --- | --- |
| `FileBrowser` | One folder: folders, entries, remote files, a details panel, uploads, and the context menu. |
| `FilePicker` | A dialog with a file browser, to pick entries. |
| `FileInput` | A form field for a reference role. It keeps a list of entries. |
| `FilePreview` | One entry: an image, a video, a PDF, an embed, or a link. |
| `ConnectionsPanel` | The connections: connect, sync, and remove. |

The hooks are `useFolder`, `useUpload`, `useSelection`, `useConnections`, and `useLabels`. All
components take the customization props `actions`, `hideActions`, `slots`, `components`,
`previews`, `on`, and `labels`. The CSS variables `--cab-*` control the theme. The React README
describes all of them.

The client sends the requests. For example:

```ts
import { createClient } from '@laravel-cabinet/react';

const cabinet = createClient();

const listing = await cabinet.list('contacts/42/photos');
const entry = await cabinet.addLink('contacts/42/documents', 'https://example.com/offer.pdf');
```

## With laravel-tenants

```toml
laravel-cabinet = { version = "0.2", features = ["tenants", "native"] }
```

```rust
laravel::db::migrations!(fn tenant_migrations = "database/tenant_migrations");

.with_providers(|providers| {
    providers.add(TenancyServiceProvider::new(cabinet::tenants::with_migrations(tenant_migrations())));
    providers.add(CabinetServiceProvider::new().without_migrations() /* … */);
})
```

Inside a tenant scope, files go to the tenant's directory on `TENANCY_DISK`, and the cabinet
tables are in the tenant's database. Deleting a tenant deletes its files. An app that moves
between the two packages must give the same prefix.

## Connectors

A connector lists and reads files in an external system. A connection is one account of a
connector. A connection shows its remote files in a mount folder, such as `connections/marketing`.
The crate stores nothing for a remote file until a user or code uses it.

| Connector | System | Versions | Changes | Thumbnails | Feeds |
| --- | --- | --- | --- | --- | --- |
| `sftp`, `ftp`, `webdav`, `s3` (feature `filesystem`) | File systems over OpenDAL | etag, or modified time and size | polling | no | — |
| `graph` | SharePoint, OneDrive, and Teams | `cTag` | delta query | yes | `@recent`, `@shared` |
| `dropbox` | Dropbox | `rev` | `list_folder/continue` | yes | — |
| `google` | Google Drive | `version` | `changes.list` | yes | `@recent`, `@shared` |

The cloud connectors `graph`, `google`, and `dropbox` are always registered. The file-system
connectors are behind the `filesystem` feature. `.connector(Graph::new())` registers a connector
of your own, or replaces a built-in one with the same name. A connector implements
`cabinet::connectors::Connector`, with `NAME`, `LABEL`, `capabilities`, `list`, `stat`, and `read`,
and it can also give `identity`, `feeds`, `config_fields`, `credential_fields`, `thumbnail`,
`changes`, `feed`, `search`, and `oauth`.

Use a remote file:

```rust
use cabinet::{Connection, Folder};

let connection = Connection::find_or_fail(&id).await?;
let folder = Folder::parse("connections/marketing/Campaigns")?;
let entry = folder.use_remote(&connection, &item_id).await?;
```

`use_remote` uses the entry of the remote file when one exists. Else it makes an entry with the
state `pending`, checks the rules of the folder, and queues the copy of the bytes. When the queue
does not run, `cabinet:sync` does the same work. Until the copy is ready, the browser shows the
thumbnail of the provider. After that, every URL serves the copy.

The sync policy says what a change or a deletion does:

```json
{ "on_change": "update", "on_delete": "keep" }
```

| Key | Values | Default |
| --- | --- | --- |
| `on_change` | `update`: copy the new version. `keep`: keep the copy. | `update` |
| `on_delete` | `keep`: keep the copy and set the state `missing`. `detach`: make it a local entry. `delete`: delete the entry. | `keep` |

An entry's own policy overrides the policy of the connection. When `on_delete` is `delete` and a
`restrict` reference holds the entry, cabinet sets `missing` instead and sends `RemoteSynced`.

The command `cabinet:sync` runs every `CABINET_SYNC_MINUTES` minutes (default 15). It reads the
changes since the connection's cursor, or it does a `stat` of each entry when the system has no
change feed. It copies entries in `pending` and tries `failed` entries again, up to five times.

Credentials are encrypted with AES-256-GCM and never go to the browser. The key comes from the
app key (`APP_KEY`) and must be the same in the two packages. The two packages can decrypt the
credentials of each other.

OAuth connectors use these routes:

- `GET /connections/connect/{connector}?name=…&mount=…` sends the user to the provider.
- `GET /connections/callback/{connector}` stores the connection and opens `CABINET_CONNECTED_URL`.

The React `ConnectionsPanel` does this for the user. It shows a form for the connectors
without OAuth. In a mount or a feed, the browser shows remote folders as folders and remote files
with a cloud badge. The actions "Add to folder…", "Copy to cabinet", "Refresh", and "Detach"
work on remote files. A remote file becomes an entry when the user picks it in a `FilePicker` or
a `FileInput`, or drags it into a folder.

Mounts are read-only in this version: the browser hides **New folder**, **Upload**, and **Add
link** in a mount or a feed.

## Configuration

The `CABINET_*` environment keys:

| Key | Default | Meaning |
| --- | --- | --- |
| `CABINET_DISK` | `local` | The disk for new files. |
| `CABINET_DIRECTORY` | `cabinet` | The directory on the disk. |
| `CABINET_CONNECTION` | the default | The database connection of the cabinet tables. |
| `CABINET_ROUTES` | `true` | Registers the HTTP API. |
| `CABINET_PREFIX` | `/cabinet` | The route prefix. |
| `CABINET_MAX_UPLOAD_MEGABYTES` | `100` | The largest upload. |
| `CABINET_URL_MINUTES` | `60` | How long signed URLs work. |
| `CABINET_REMOTE_MAX_MEGABYTES` | `100` | The largest remote file to copy. |
| `CABINET_SYNC_MINUTES` | `15` | The sync schedule. `0` turns it off. |
| `CABINET_CONNECTED_URL` | `/` | Where OAuth goes back to. |
| `CABINET_IMGPROXY_URL`, `CABINET_IMGPROXY_KEY`, `CABINET_IMGPROXY_SALT` | | imgproxy. |
| `CABINET_CLOUDFLARE_ZONE` | | Cloudflare Images. |
| `CABINET_GRAPH_CLIENT_ID`, `CABINET_GRAPH_CLIENT_SECRET`, `CABINET_GRAPH_TENANT` | | Microsoft Graph. The tenant is `common` by default. |
| `CABINET_DROPBOX_KEY`, `CABINET_DROPBOX_SECRET` | | Dropbox. |
| `CABINET_GOOGLE_CLIENT_ID`, `CABINET_GOOGLE_CLIENT_SECRET` | | Google Drive. |

A fixed folder can name another disk with `disk = "private"`. The disk must be configured.

## Commands

Run the commands with the Laravel CLI, or through Cargo:

```sh
laravel cabinet:variants --variant thumb
cargo run -- cabinet:sync
```

| Command | Does |
| --- | --- |
| `cabinet:variants [--variant <name>] [--fresh]` | Makes the native variants ahead of the first request. `--fresh` makes them again. |
| `cabinet:refresh` | Asks the sources again about their items, and updates the titles and URLs of records. |
| `cabinet:sync` | Syncs every active connection, and copies the files that wait. Also runs on a schedule. |
| `cabinet:clean [--dry-run]` | Removes the references of models that no longer exist. `--dry-run` only lists them. |

## Escape hatches

| Hatch | How |
| --- | --- |
| Your own routes and middleware | `CABINET_ROUTES=false` and `cabinet::http::routes(route, "/files", 100)` |
| Another disk for one fixed folder | `#[folder("contracts", disk = "private")]` |
| A check of your own for one folder | `#[folder("contracts", validate = crate::rules::signed_pdf)]` |
| Another storage layout for new files | `.layout(\|entry, name\| format!("media/{}/{name}", entry.id))` |
| Another kind detection | `.kind_of(\|mime, name\| Kind::detect(mime, name))` |
| Extra fields in the JSON of entries | `.extra(\|entry\| …)`, which follows |
| Direct access to the tables | `cabinet::tables::table(cabinet::tables::ENTRIES)` and the query builder |
| Own sources, connectors, transformers, actions | The traits `Source`, `Connector`, `Transformer`, and `ActionHandler` |

The `extra` hatch gives the app's own fields to each entry in JSON:

```rust
.extra(|entry| {
    let mut extra = serde_json::Map::new();
    extra.insert("starred".to_owned(), entry.metadata["app"]["starred"].clone());
    extra
})
```

A folder check gets a `cabinet::Candidate` with the folder, the name, the kind, the source, the
size, and the MIME type. It returns `Ok(())` or `Err(message)`:

```rust
fn signed_pdf(candidate: &cabinet::Candidate<'_>) -> Result<(), String> {
    if candidate.name.ends_with(".signed.pdf") {
        Ok(())
    } else {
        Err("this folder accepts signed PDFs only".to_owned())
    }
}
```

## Limits

These come from Laravel Rust 0.2:

- Disks are local, S3, and Laravel Cloud. There is no way to add a driver of your own, such as FTP.
- The visibility of a file is a property of the disk, not of the file. Private files use temporary
  URLs or the API.
- A request can ask for one byte range, not several.

## Links

- [Website](https://laravel-cabinet.mateffy.org) and [live demo](https://laravel-cabinet.mateffy.org/demo/)
- [Specification](../spec/SPEC.md), the contract that both packages implement
- [Concept](CONCEPT.md), the design of the crate
- [React package](https://github.com/mateffy/laravel-cabinet/blob/main/react/README.md) and [npm](https://www.npmjs.com/package/@laravel-cabinet/react)
- [PHP package](https://github.com/mateffy/laravel-cabinet/blob/main/php/README.md) and [Packagist](https://packagist.org/packages/mateffy/laravel-cabinet), with the same features
- [crates.io](https://crates.io/crates/laravel-cabinet) and [docs.rs](https://docs.rs/laravel-cabinet)

## License

MIT. See [LICENSE.md](LICENSE.md).
