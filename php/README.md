# laravel-cabinet for PHP

`mateffy/laravel-cabinet` adds files and folders to a Laravel app:

- Each model has a folder of its own, with fixed folders that you declare in code.
- Users add folders anywhere inside a model folder, also inside fixed folders.
- A folder holds entries: a file on a disk, a link, a video on YouTube or Vimeo, or a model of your app.
- Folders have rules: the kinds, the sources and the size of the files that they accept.
- Models use entries in roles, such as the cover or the gallery of a listing. These are references.
- Image variants, such as a thumbnail, come from one enum.
- An HTTP API serves the React components of `@laravel-cabinet/react`.

This is version 2. It uses the same database tables, the same disk layout and the same HTTP API as the Rust crate `laravel-cabinet`. An app can move from one package to the other on the same database and the same disk.

Requirements: PHP 8.3 or later, Laravel 12 or 13, and the GD or Imagick extension for image variants.

## Contents

- [Install](#install)
- [Declare variants and folders](#declare-variants-and-folders)
- [Add entries to folders](#add-entries-to-folders)
- [Read and change entries](#read-and-change-entries)
- [User folders](#user-folders)
- [Records](#records)
- [References](#references)
- [Sources](#sources)
- [Variants and transformers](#variants-and-transformers)
- [The HTTP API](#the-http-api)
- [Server actions](#server-actions)
- [Events](#events)
- [Escape hatches](#escape-hatches)
- [Commands](#commands)
- [Upgrade from cabinet 1](#upgrade-from-cabinet-1)
- [Configuration](#configuration)
- [The database](#the-database)
- [What changed from version 1](#what-changed-from-version-1)

## Install

1. Install the package:

   ```bash
   composer require mateffy/laravel-cabinet
   ```

2. Run the migration. It makes the tables `cabinet_meta`, `cabinet_folders`, `cabinet_entries`, `cabinet_references` and `cabinet_connections`:

   ```bash
   php artisan migrate
   ```

3. Publish the configuration file. This step is optional:

   ```bash
   php artisan vendor:publish --tag=cabinet-config
   ```

4. Register an authorizer in a service provider. The HTTP API is on by default. Without an authorizer, the app does not start:

   ```php
   use Cabinet\Action;
   use Cabinet\Facades\Cabinet;
   use Cabinet\Target;

   public function boot(): void
   {
       Cabinet::authorize(fn (?User $user, Action $action, Target $target) => $user !== null);
   }
   ```

## Declare variants and folders

Declare the image variants of the app in one backed enum. The value of a case is the name of the variant. Give each case one size: `cover`, `contain`, `fill`, `width` or `height`. A case without the attribute keeps the original size.

```php
use Cabinet\Attributes\Variant as Size;
use Cabinet\Format;
use Cabinet\Variants;

enum Variant: string implements Variants
{
    #[Size(cover: [320, 320], format: Format::Webp)]
    case Thumb = 'thumb';

    #[Size(contain: [1200, 1200], format: Format::Webp, quality: 80)]
    case Card = 'card';

    #[Size(width: 1920)]
    case Large = 'large';
}
```

| Size | Result |
|---|---|
| `cover: [w, h]` | Exactly `w × h`. The image scales to cover the box, then cabinet crops the center. |
| `contain: [w, h]` | The image fits in `w × h` and keeps its aspect ratio. |
| `fill: [w, h]` | Exactly `w × h`. The image stretches. |
| `width: w` | Width `w`. The height keeps the aspect ratio. |
| `height: h` | Height `h`. The width keeps the aspect ratio. |

A variant is never larger than the original, except `cover` and `fill`. The default quality is 82.

Declare the fixed folders of a model in a second enum. The value of a case is the name of the folder in paths:

```php
use Cabinet\Attributes\Folder;
use Cabinet\Folders;
use Cabinet\Kind;
use Cabinet\Sources\YouTube;

enum ContactFolder: string implements Folders
{
    #[Folder(accepts: [Kind::Image], single: true, variants: [Variant::Thumb])]
    case Photo = 'photo';

    #[Folder(label: 'Contracts & letters', accepts: [Kind::Pdf, Kind::Document], max_megabytes: 20)]
    case Documents = 'documents';

    #[Folder(accepts: [Kind::Video], sources: [YouTube::class])]
    case Videos = 'videos';
}
```

| Option | Meaning |
|---|---|
| `label` | The name that the browser shows. The default is the value of the case, with a capital first letter. |
| `accepts` | The kinds that the folder accepts. Empty means all kinds. |
| `sources` | The sources that the folder accepts, by name or by class. Empty means all sources. |
| `max_megabytes` | The largest file. |
| `single` | The folder holds one entry. A new entry replaces the old entries. |
| `variants` | The variants that images in this folder get. |
| `disk` | The disk for new files in this folder, instead of `CABINET_DISK`. |
| `validate` | A class that implements `Cabinet\FolderRule`, for a check of your own. |

The kinds are `image`, `video`, `audio`, `pdf`, `document`, `spreadsheet`, `presentation`, `archive`, `text`, `link`, `record` and `other`.

Give the model the interface `HasFolder`, the trait `InteractsWithFolder`, and two constants:

```php
use Cabinet\HasFolder;
use Cabinet\InteractsWithFolder;

class Contact extends Model implements HasFolder
{
    use InteractsWithFolder;

    public const BASE = 'contacts';
    public const FOLDERS = ContactFolder::class;

    public function folderLabel(): string
    {
        return $this->name;
    }
}
```

The folder of contact 42 is `contacts/42`. Its fixed folders are `contacts/42/photo`, `contacts/42/documents` and `contacts/42/videos`. The trait gives these methods. You can replace each one:

| Method | Default |
|---|---|
| `folderKey()` | The model key. |
| `folderLabel()` | The folder key. |
| `findForFolder($key)` | The model with this key. |
| `listForFolder()` | No models. Return models to list them in `BASE`. |

Register the enum and the models in `config/cabinet.php`:

```php
'variants' => App\Files\Variant::class,

'models' => [App\Models\Contact::class],

'fixed' => ['shared' => App\Files\SharedFolder::class],
```

You can also register them in a service provider with `Cabinet::variants()`, `Cabinet::model()` and `Cabinet::fixed()`. `fixed()` puts fixed folders at a path that is not a model folder, such as `shared`.

## Add entries to folders

```php
use Cabinet\Folder;

$contact->files(ContactFolder::Photo)->addUpload($request->file('photo'));
$contact->files(ContactFolder::Documents)->addBytes('offer.pdf', $pdf);
$contact->files(ContactFolder::Videos)->addUrl('https://youtu.be/dQw4w9WgXcQ');
$contact->folder()->addRecord($contract);
Folder::at('reports/2026')->addBytes('summary.csv', $csv);
```

Each method returns the new `Cabinet\Models\Entry`. When the folder does not accept the entry, the method throws `Cabinet\Exceptions\Rejected`. The HTTP API answers with a 422 and a message, for example:

- `this folder accepts image, not pdf`
- `this folder accepts entries from youtube, not from vimeo`
- `this folder accepts files of up to 20.0 MB, and this file has 31.5 MB`

`add()` also gives the entries that a `single` folder replaced:

```php
$added = $folder->add(Contents::upload($file));
$added->entry;    // The new entry.
$added->replaced; // The IDs of the entries that the folder dropped.
```

The MIME type of a file comes from its first bytes. When the bytes do not tell the type, or when they tell a ZIP file, the type comes from the name. The kind comes from the MIME type, and from the extension when the MIME type gives `other`.

The original goes to `{CABINET_DIRECTORY}/{entry id}/original.{ext}` on the disk. An entry owns its bytes. When you delete an entry, cabinet deletes its original and its variants.

## Read and change entries

```php
$folder = $contact->files(ContactFolder::Photo);

$folder->entries();                // The entries, in order.
$folder->first();                  // The first entry, or null.
$folder->firstUrl(Variant::Thumb); // The URL of the variant of the first entry, or null.
$folder->list();                   // The folder as the browser shows it.
$folder->rules();                  // The rules, after the narrowing of user folders.

$entry->url(Variant::Thumb); // The URL of a variant.
$entry->originalUrl();       // The URL of the file, or of the page of the item.
$entry->downloadUrl();       // A URL that downloads the file.
$entry->info();              // The title, the author and the thumbnail that the source found.
$entry->references;          // Where models use the entry.
```

Change entries with these methods:

```php
$entry->rename('Offer 2026.pdf');
$entry->moveTo($globex->files(ContactFolder::Documents));
$entry->reposition(0);
$copy = $entry->duplicateTo('archive/2026');
$entry->delete();
```

A duplicate is a new entry with its own ID and a copy of the bytes and the variants. A duplicate of a link or a record copies the row only.

## User folders

Users and code make user folders at run time. A user folder inside a fixed folder gets the rules of the fixed folder. It can narrow the rules, but it cannot widen them.

```php
$trip = $contact->files(ContactFolder::Documents)->create('Site visit');
$pdfs = $trip->create('PDFs only', Rules::make(accepts: [Kind::Pdf]));

$trip->rename('Visit');
$trip->moveTo('archive');
$trip->delete(); // Deletes the folder and everything in it.
```

Code can add to a folder that nobody made. Cabinet stores the folders on the way, so the browser shows them. Users cannot rename, move or delete fixed folders and model folders. A folder name cannot start with `@`. These names are for feeds.

## Records

A record is a model of the app in a folder. The model needs a morph alias and the interface `Placeable`:

```php
use Cabinet\Placeable;

class Contract extends Model implements Placeable
{
    public function recordKey(): string { return (string) $this->getKey(); }
    public function recordTitle(): string { return "Contract #{$this->number}"; }
    public function recordUrl(): ?string { return route('contracts.show', $this); }
}

Relation::enforceMorphMap(['contract' => Contract::class]);
```

The entry stores the title and the URL. `php artisan cabinet:refresh` updates them.

## References

A reference says: this model uses this entry in this role. The entry stays in its home folder. Many references can point to one entry.

Declare the roles in a backed enum:

```php
use Cabinet\Attributes\Reference;
use Cabinet\OnDelete;
use Cabinet\References;

enum ListingRef: string implements References
{
    #[Reference(one: true, accepts: [Kind::Image])]
    case Cover = 'cover';

    #[Reference(accepts: [Kind::Image, Kind::Video], max: 20)]
    case Gallery = 'gallery';

    #[Reference(one: true, accepts: [Kind::Pdf], onDelete: OnDelete::Restrict)]
    case Contract = 'contract';
}
```

Give the model the interface `HasReferences`, the trait `InteractsWithReferences`, the constant `REFERENCES`, and a morph alias. Register the model with `Cabinet::model()`. The app does not start when a registered model with references has no morph alias.

```php
class Listing extends Model implements HasReferences, Placeable
{
    use InteractsWithReferences;

    public const REFERENCES = ListingRef::class;
}
```

Use the roles:

```php
$listing->references(ListingRef::Cover)->attach($entry);
$listing->references(ListingRef::Gallery)->sync($ids);
$listing->references(ListingRef::Gallery)->detach($entry);
$listing->references(ListingRef::Gallery)->entries();
$listing->references(ListingRef::Cover)->firstUrl(Variant::Thumb);
```

- `attach()` on a `one` role replaces the entry that was there.
- `attach()` on a list adds the entry at the end. An entry that is in the role already stays where it is.
- `sync()` makes the role hold exactly these entries, in this order.
- Each `attach()` and `sync()` checks the rules of the role.
- For IDs from a request, use `attachFor($request, $entry)` and `syncFor($request, $ids)`. These methods also make sure that the user can view the home folder of each entry.

The `FileInput` of the React package sends entry IDs. Give them to `syncFor()`:

```tsx
<FileInput name="gallery" label="Gallery" value={gallery} onChange={setGallery} accept={['image']} max={20} />
```

```php
$listing->references(ListingRef::Gallery)->syncFor($request, $request->input('gallery', []));
```

When a model that exists uses an entry in a `restrict` role, cabinet refuses to delete the entry. The HTTP API answers with a 409 and the message `this entry is used by {title} as {role}`. When you delete a model, the trait removes its references.

A string role, such as `$listing->references('attachments')`, is an escape hatch. It has no rules: it is a list, and deleting an entry removes the reference.

## Sources

A source reads an item ID from a URL and describes the item. It stores no bytes.

| Source | Accepts | Kind |
|---|---|---|
| `disk` | uploads, and bytes from code | from the file |
| `link` | `http`, `https`, and the schemes that you allow | `link`, or the kind of the scheme |
| `youtube` | `youtube.com/watch?v=`, `youtu.be/`, `/shorts/`, `/embed/`, `/live/` | `video` |
| `vimeo` | `vimeo.com/{id}`, `player.vimeo.com/video/{id}` | `video` |
| `record` | records from code | `record` |

A URL goes to the first source that recognizes it. `link` comes last. To allow more link schemes, use a `Scheme`:

```php
use Cabinet\Sources\Link;
use Cabinet\Sources\Scheme;

Cabinet::source(Link::make()->scheme(
    Scheme::make('spotify')
        ->kind(Kind::Audio)
        ->embed(fn (string $uri) => 'https://open.spotify.com/embed/track/'.basename(str_replace(':', '/', $uri))),
));
```

For a source of your own, extend `Cabinet\Sources\BaseSource`. `Cabinet\Sources\Oembed::fetch($endpoint, $url)` asks an oEmbed endpoint for the title, the author and the thumbnail.

## Variants and transformers

A transformer makes the variants. Set it with `transformer` in `config/cabinet.php`, or with `Cabinet::transformer()`.

| Transformer | What it does |
|---|---|
| `native` | Makes the variants in the app with Intervention Image, on the first request or with `cabinet:variants`. It stores them next to the original. |
| `imgproxy` | Gives a signed imgproxy URL. Stores nothing. Set `CABINET_IMGPROXY_URL`, `CABINET_IMGPROXY_KEY` and `CABINET_IMGPROXY_SALT`. |
| `cloudflare` | Gives a Cloudflare Images URL. Stores nothing. Set `CABINET_CLOUDFLARE_ZONE`. |
| `null` | No variants. The URL of a variant is the URL of the original. |

When the imgproxy or Cloudflare keys are set, the default is that transformer. Else the default is `native`.

## The HTTP API

The routes are under `CABINET_PREFIX` (default `/cabinet`), with the `web` middleware.

| Method and path | Does |
|---|---|
| `GET /folders?path=…&search=…` | Lists a folder. |
| `POST /folders` | Makes a user folder. |
| `PATCH /folders` | Renames or moves a user folder. |
| `DELETE /folders` | Deletes a user folder and everything in it. |
| `POST /entries` | Uploads a file. |
| `POST /links` | Adds a link. |
| `GET /entries/{id}` | Gives the entry and its references. |
| `PATCH /entries/{id}` | Renames, moves or reorders the entry. |
| `DELETE /entries/{id}` | Deletes the entry. |
| `POST /entries/{id}/duplicates` | Duplicates the entry. |
| `GET /entries/{id}/content` | Gives the file, inline. |
| `GET /entries/{id}/download` | Gives the file, as a download. |
| `GET /entries/{id}/variants/{variant}` | Gives the variant, or a redirect to it. |
| `POST /actions/{action}` | Runs a server action. |

Before each request, cabinet asks the authorizer. The actions are `View`, `Create`, `Update`, `Delete`, `Manage` and `Run`. The target has the folder, and the entry or the name of the server action when there is one:

```php
Cabinet::authorize(function (?User $user, Action $action, Target $target): bool {
    if ($user === null) {
        return false;
    }

    return match ($target->folder->segments()[0] ?? null) {
        'contacts' => $user->can('see-contacts'),
        default => $action === Action::View,
    };
});
```

When the authorizer refuses, the answer is a 403 with `{ "message": "this action is not allowed" }`.

The React components use the API:

```tsx
import { CabinetProvider, createClient, FileBrowser } from '@laravel-cabinet/react';
import '@laravel-cabinet/react/styles.css';

const cabinet = createClient();

export function ContactFiles({ contactId }: { contactId: number }) {
  return (
    <CabinetProvider client={cabinet}>
      <FileBrowser root={`contacts/${contactId}`} thumbnail="thumb" height={560} />
    </CabinetProvider>
  );
}
```

To register the routes yourself, for example with other middleware, set `CABINET_ROUTES=false`. Then call `Cabinet::routes()` in a route group:

```php
Route::middleware(['web', 'auth'])->group(fn () => Cabinet::routes());
```

## Server actions

A server action shows in the context menu of the browser and runs on the server:

```php
use Cabinet\Actions\ActionInput;
use Cabinet\Actions\ActionResult;
use Cabinet\Actions\ServerAction;

Cabinet::action(
    ServerAction::make('send-to-client', 'Send to client')
        ->icon('send')
        ->kinds([Kind::Pdf])
        ->many()
        ->input([ActionInput::text('note', 'Note')])
        ->handle(function (Collection $entries, array $input, ?User $user) {
            Mail::to($user)->send(new Documents($entries, $input['note'] ?? null));

            return ActionResult::make()->message('Sent');
        }),
);
```

Before the handler runs, the authorizer gets `Action::Run` for each entry. `$target->action` has the name of the action.

The built-in actions are `download`, `rename`, `move`, `duplicate`, `delete` and `refresh`. To remove one, call `Cabinet::removeAction('delete')`. To replace one, register an action with the same name.

## Events

After-events are Laravel events in `Cabinet\Events`: `Added`, `Updated`, `Deleted`, `Duplicated`, `FolderCreated`, `FolderUpdated`, `FolderDeleted`, `Referenced`, `Unreferenced` and `VariantMade`. Listeners can be queued.

Before-events run in the request: `Adding`, `Updating`, `Deleting` and `Referencing`. A listener can stop the action with `reject()`. The HTTP API answers with a 422 and the message. `Adding` can also change the name, the folder and `metadata.app`. `Updating` can change the name and the folder.

```php
Event::listen(function (Adding $event) {
    if (str_ends_with($event->name, '.exe')) {
        $event->reject('programs are not allowed');
    }
    $event->setName(Str::lower($event->name));
});
```

## Escape hatches

| Hatch | How |
|---|---|
| Your own routes and middleware | `CABINET_ROUTES=false` and `Cabinet::routes()` |
| Another disk for one fixed folder | `#[Folder(disk: 'private')]` |
| A check of your own for one folder | `#[Folder(validate: SignedPdfs::class)]` |
| Another storage layout for new files | `Cabinet::layoutUsing(fn (Entry $entry, string $file) => "files/{$entry->id}/{$file}")` |
| Another kind detection | `Cabinet::kindUsing(fn (string $mime, string $name) => Kind::ofFile($mime, $name))` |
| Extra fields in the JSON of entries | `Cabinet::extraUsing(fn (Entry $entry) => ['starred' => $entry->metadata['app']['starred'] ?? false])` |
| A prefix for each tenant | `Cabinet::tenantPrefixUsing(fn () => 'tenants/'.tenant()->id)` |
| Direct access to the tables | The models `Entry`, `Folder`, `Reference` and `Connection` in `Cabinet\Models` |
| Sources, transformers and actions of your own | The interfaces `Source` and `Transformer`, and the class `ServerAction` |

A folder rule gets a `Cabinet\Candidate` with the folder, the name, the kind, the source, the size and the MIME type. To refuse the entry, it returns a message. To accept the entry, it returns `null`.

## Commands

| Command | Does |
|---|---|
| `php artisan cabinet:variants` | Makes the variants of the native transformer before the first request. `--variant=thumb` makes one variant. `--fresh` makes them again. |
| `php artisan cabinet:refresh` | Asks the sources again about their items, and updates the titles and the URLs of records. |
| `php artisan cabinet:clean` | Removes the references of models that no longer exist. `--dry-run` only lists them. |
| `php artisan cabinet:upgrade` | Moves the data of cabinet 1 into the tables of cabinet 2. `--dry-run` writes nothing. `--move` moves the files and makes the variants. `--drop-old` drops the old tables. |

## Upgrade from cabinet 1

Four steps move an app from `capevace/cabinet` 1 to this package. The contract is [section 18 of the specification](../spec/SPEC.md#18-upgrading-from-php-cabinet-1).

1. **Change the package.**

   ```bash
   composer remove capevace/cabinet
   composer require mateffy/laravel-cabinet:^2.0
   php artisan migrate
   ```

2. **Run Rector.** It changes the interfaces, the traits, the exceptions, and the facade calls into calls on the model:

   ```bash
   vendor/bin/rector process --config vendor/mateffy/laravel-cabinet/php/rector.php
   ```

   The set is `Cabinet\Rector\CabinetSetList::UPGRADE_2_0`. Review the diff. A string role is allowed, so code that cabinet 1 wrote keeps working until the app declares its role enums.

3. **Do the parts that need judgment.** The agent skill `php/skills/cabinet-upgrade/SKILL.md` declares the role enums, maps the directories to fixed or user folders, sets the morph aliases, replaces the Filament finder with the React components, and writes the authorizer.

4. **Move the data.**

   ```bash
   php artisan cabinet:upgrade --dry-run
   php artisan cabinet:upgrade
   ```

   The old tables stay until `php artisan cabinet:upgrade --drop-old`. The command can run again: it skips the entries and references that it made before. Add `--move` to move the files into the layout of the package and make the variants. Take a backup of the disk before `--move`.

A protected directory with a translation key is a candidate for a fixed folder. The command lists it and skips it and everything inside it. Declare the fixed folder, then run the command again.

## Configuration

| Key | Default | Meaning |
|---|---|---|
| `CABINET_DISK` | `local` | The disk for new files. |
| `CABINET_DIRECTORY` | `cabinet` | The directory on the disk. |
| `CABINET_CONNECTION` | the default | The database connection of the cabinet tables. |
| `CABINET_ROUTES` | `true` | Register the HTTP API. |
| `CABINET_PREFIX` | `/cabinet` | The route prefix. |
| `CABINET_MAX_UPLOAD_MEGABYTES` | `100` | The largest upload. |
| `CABINET_URL_MINUTES` | `60` | How long temporary URLs work. |
| `CABINET_IMGPROXY_URL`, `CABINET_IMGPROXY_KEY`, `CABINET_IMGPROXY_SALT` | | imgproxy. |
| `CABINET_CLOUDFLARE_ZONE` | | Cloudflare Images. |

The configuration file also has the keys for connectors: `CABINET_REMOTE_MAX_MEGABYTES`, `CABINET_SYNC_MINUTES`, `CABINET_CONNECTED_URL`, and the keys of Microsoft Graph, Dropbox and Google. The connectors come in a later release.

The app does not start when one of these conditions is true:

- The HTTP API is on, and there is no authorizer.
- A folder uses a variant or a source that is not registered.
- A registered model with references or records has no morph alias.
- The database connection of the cabinet tables has a table prefix.
- The tables have a schema version that is newer than this package.

The check runs after the app boots. Console commands skip it, so that `composer install` and `php artisan migrate` work. Tests do the check.

## The database

- The table names are fixed. The connection must not have a table prefix.
- IDs are lowercase ULIDs in `varchar(26)` columns.
- Times are Unix seconds in integer columns. The models use `$dateFormat = 'U'`.
- Cabinet writes JSON without escaped slashes and without escaped Unicode.
- `cabinet_meta` holds `schema_version`. The value for this version is `2`.

The Rust crate has a migration with the same name, `2026_12_10_000000_create_cabinet_tables`. The app that migrates first makes the tables. The migration makes each table only when it does not exist.

## What changed from version 1

Version 2 replaces these parts of `capevace/cabinet` 1.0:

- The tables `cabinet:directories`, `cabinet:file_refs` and `cabinet:basic_files`. Version 2 uses `cabinet_folders`, `cabinet_entries` and `cabinet_references`.
- The Spatie Media Library source. Files are entries with bytes on a disk.
- `HasFiles` and `InteractsWithFiles`. Use `HasReferences` and `InteractsWithReferences`.
- The Filament form contracts of sources. The Filament UI works only with version 1.

[Upgrade from cabinet 1](#upgrade-from-cabinet-1) has the four steps that move an app to version 2.

## License

MIT. See [LICENSE](LICENSE).
