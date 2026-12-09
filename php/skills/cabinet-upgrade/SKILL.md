---
name: cabinet-upgrade
description: >-
  Upgrade a Laravel application from PHP cabinet 1 (capevace/cabinet) to
  cabinet 2 (mateffy/laravel-cabinet). Use when the app uses HasFiles,
  InteractsWithFiles, fileRef, fileRefs, Cabinet::attach, syncOne, syncMany or
  the capevace/cabinet tables. Runs the Rector set, declares role enums, maps
  directories to folders, sets morph aliases, replaces the Filament finder with
  the React components, writes the authorizer, and moves the data with
  php artisan cabinet:upgrade.
---

# Upgrade from cabinet 1

This skill moves one Laravel application from `capevace/cabinet` 1 to
`mateffy/laravel-cabinet` 2. The contract is `spec/SPEC.md` section 18. Read it
before you start.

The Rector set and `php artisan cabinet:upgrade` do the mechanical work. You do
the parts that need judgment. Do not guess. Ask the user when a choice changes
data.

## Before you start

1. Make a branch.
2. Take a backup of the database.
3. Take a backup of the disks that cabinet 1 used. `--move` moves the original
   files. The old Media Library rows still point to the old paths.
4. Read `vendor/mateffy/laravel-cabinet/php/README.md`. It describes the version 2 API.
5. Find the cabinet 1 code:

   ```bash
   grep -rn "HasFiles\|InteractsWithFiles\|fileRef(\|fileRefs(\|Cabinet::attach\|Cabinet::syncOne\|Cabinet::syncMany" app resources routes config database
   ```

   Treat every result as a place to review after Rector.

## Step 1: Change the package

```bash
composer remove capevace/cabinet
composer require mateffy/laravel-cabinet:^2.0
php artisan migrate
```

The namespace stays `Cabinet\`. The migration makes the version 2 tables. It
does not touch the version 1 tables.

The app does not start when the HTTP API is on and no authorizer is registered.
If the app cannot start before step 7, set `CABINET_ROUTES=false` until the
authorizer is in place, or add the authorizer first.

## Step 2: Run the Rector set

The set is `Cabinet\Rector\CabinetSetList::UPGRADE_2_0`. The package ships a
configuration that uses it:

```bash
vendor/bin/rector process --config vendor/mateffy/laravel-cabinet/php/rector.php
```

To change one directory only, give it as the path:

```bash
vendor/bin/rector process app/Models app/Filament --config vendor/mateffy/laravel-cabinet/php/rector.php
```

The set changes these mechanically:

| Cabinet 1 | Cabinet 2 |
|---|---|
| `Cabinet\HasFiles`, `Cabinet\InteractsWithFiles` | `Cabinet\HasReferences`, `Cabinet\InteractsWithReferences` |
| `$model->fileRef('cover')`, `$model->fileRefs('gallery')` | `$model->references('cover')`, `$model->references('gallery')` |
| `Cabinet::attach($file, to: $model, as: 'cover')` | `$model->references('cover')->attach($file)` |
| `Cabinet::syncMany($model, 'gallery', $files)` | `$model->references('gallery')->sync($files)` |
| `Cabinet::syncOne($model, 'cover', $file)` | `$model->references('cover')->sync(array_filter([$file]))` |
| `FileNotFound`, `FileStillReferenced`, `FileTypeNotAccepted`, `InvalidFileData`, `WrongSource` | `EntryNotFound`, `EntryInUse`, `Rejected`, `Rejected`, `UnknownSource` |

The facade class keeps its name. Only the calls on it change.

A reference without a role in cabinet 1 becomes the role `default`. The upgrade
command writes the same role.

After the run:

1. Read the diff.
2. Check every `references()` call. It returns a `Cabinet\Role`, not an Eloquent
   relation. Code that used the relation for a query must use the version 2 API:
   `->entries()`, `->first()`, `->ids()`, `->attach()`, `->sync()`,
   `->detach()`.
   - `attach()` takes one entry. A v1 `Cabinet::attach()` that received a list
     becomes `->attach($list)`. Change it to `->sync($list)`.
   - `Cabinet::attach(..., order: 3)` loses the order: cabinet 2 adds the entry
     at the end. Use `sync()` with the full list when the order matters.
3. Replace `$model->all_file_refs()` by hand. Rector does not change it, and
   version 2 has no replacement. Read the entries of each role with
   `$model->references($role)->entries()`, or read the table with
   `Cabinet\Models\Reference`.
4. Check every place that makes or catches the renamed exceptions:
   - `EntryNotFound` takes the entry ID. It prints `no entry {id}`.
   - `EntryInUse` takes the title of the model and the role. It needs two
     arguments.
   - `UnknownSource` takes the source name. It prints `no source {name}`.
   - `Rejected` takes the message. It is the 422 of a rule.

   Code that threw `FileStillReferenced` with one message must become
   `throw new EntryInUse($title, $role)` or `throw new Rejected($message)`.
5. Run the tests.

## Step 3: Declare the role enums

The old `attached_as` strings are the roles. List them, with the models that use
them:

```bash
php artisan tinker --execute="dump(DB::table('cabinet:file_refs')->select('attached_to_type', 'attached_as')->distinct()->orderBy('attached_as')->get()->all());"
```

Use `cabinet_file_refs` when the app renamed the table. The command accepts
both names.

For each model with references:

1. Make a backed enum. The value is the old `attached_as` string. Add the
   `#[Reference]` attribute to each case: `one`, `accepts`, `sources`,
   `max_megabytes`, `max` and `onDelete`.
2. Give the enum to the model as the constant `REFERENCES`.
3. Let the model implement `Cabinet\HasReferences` and use
   `Cabinet\InteractsWithReferences`.

```php
use Cabinet\Attributes\Reference;
use Cabinet\Kind;
use Cabinet\References;

enum ListingRef: string implements References
{
    #[Reference(one: true, accepts: [Kind::Image])]
    case Cover = 'cover';

    #[Reference(accepts: [Kind::Image, Kind::Video], max: 20)]
    case Gallery = 'gallery';
}
```

```php
final class Listing extends Model implements HasReferences
{
    use InteractsWithReferences;

    public const REFERENCES = ListingRef::class;
}
```

Rules of thumb:

- A role that the form showed as a single file is `one: true`.
- A role with an ordered list is a list. Set `max` when the old form had a limit.
- Use `onDelete: OnDelete::Restrict` only when deleting a file must be refused
  while a model uses it. The default is `detach`.
- A string role keeps working without an enum. It has no rules, it is a list,
  and it detaches. Leave a string role until the app can declare its rules.

## Step 4: Map the directories to folders

Version 1 has one tree of `cabinet:directories`. Version 2 has user folders in
`cabinet_folders`, and fixed folders that code declares. A fixed folder is not a
row in `cabinet_folders`.

Run the command in dry-run mode:

```bash
php artisan cabinet:upgrade --dry-run
```

The command lists every protected directory with a translation key. These are
candidates for a fixed folder, such as a library or a shared folder. The command
does not guess the base path, and it skips the candidate and everything inside
it.

For each candidate:

1. Read the translation key and the app code that used the directory. The key
   and the `findOrCreateDirectory` call show its purpose.
2. Declare the fixed folder in a `Folders` enum:

   ```php
   use Cabinet\Attributes\Folder;
   use Cabinet\Folders;

   enum SharedFolder: string implements Folders
   {
       #[Folder(label: 'Company library')]
       case Library = 'library';
   }
   ```

3. Register it at the path that the app uses. For a fixed folder of a model,
   give the enum as `FOLDERS` and the base as `BASE`. For a folder that no model
   owns, register it in a service provider:

   ```php
   Cabinet::fixed(SharedFolder::class, 'shared');
   ```

4. Move the old rows and files to that path by hand, or let the command place
   the entries when the path matches. Then run `php artisan cabinet:upgrade
   --dry-run` again. The candidate must be gone from the list.

When a candidate must stay a user folder, clear `is_protected` and
`translation_key` in the old row. The command then moves it as a user folder.

Every other directory becomes a user folder with the same name and parent. The
command writes those rows.

## Step 5: Set the morph aliases

Version 2 stores the model type of a reference as the morph alias. The old
`attached_to_type` value must stay the same string, because the Rust crate and
the PHP package read the same rows.

Add every model with references or records to the morph map, in a service
provider:

```php
use Illuminate\Database\Eloquent\Relations\Relation;

Relation::enforceMorphMap([
    'listing' => \App\Models\Listing::class,
    'contact' => \App\Models\Contact::class,
]);
```

The type strings must be the old `attached_to_type` values. Check them:

```bash
php artisan tinker --execute="dump(DB::table('cabinet:file_refs')->distinct()->pluck('attached_to_type')->all());"
```

When a model has no alias, the command refuses to run and prints the message of
the boot check. Add the alias, then run the command again.

## Step 6: Replace the Filament finder with the React components

The Filament UI of `capevace/cabinet-ui` works only with cabinet 1. Remove it
and use `@laravel-cabinet/react`.

1. Install the components:

   ```bash
   npm install @laravel-cabinet/react
   ```

2. Put `CabinetProvider` around the part of the app that shows files, and
   import the stylesheet one time:

   ```tsx
   import { CabinetProvider, createClient } from '@laravel-cabinet/react';
   import '@laravel-cabinet/react/styles.css';

   const cabinet = createClient();

   export function App({ children }: { children: React.ReactNode }) {
     return <CabinetProvider client={cabinet}>{children}</CabinetProvider>;
   }
   ```

3. Replace the finder with `FileBrowser`:

   ```tsx
   <FileBrowser root={`crm/contacts/${contact.id}`} thumbnail="thumb" height={560} />
   ```

4. Replace the Filament `FileInput` with the React `FileInput`. Send the entry
   IDs in the role. The server syncs the role:

   ```tsx
   <FileInput name="gallery" label="Gallery" value={gallery} onChange={setGallery} accept={['image']} max={12} />
   ```

   In a Livewire or Inertia form, keep the chosen entries in the component state
   and put `ids(entries)` in the form data. The server action calls
   `$model->references(Role::Gallery)->syncFor($request, $request->input('gallery', []))`.
5. Remove the Filament form components, the `x-cabinet::finder` Blade component
   and the `cabinet-ui` package. Read `react/README.md` for the other props.

## Step 7: Write the authorizer

Version 2 asks one function who may do what. It is required when the HTTP API is
on:

```php
use Cabinet\Action;
use Cabinet\Facades\Cabinet;
use Cabinet\Target;

public function boot(): void
{
    Cabinet::authorize(fn (?User $user, Action $action, Target $target) => match (true) {
        $user === null => false,
        $user->isAdmin() => true,
        default => $user->can('cabinet.'.$action->value, $target->folder),
    });
}
```

The old Filament policies do not apply to the HTTP API. Use the same rules that
the app used for the finder: a user sees the folder of a model that the user may
view.

Check the boot. Open `/cabinet/folders` in the app, or run the test suite of the
app. The boot check does not run in a console command. The app must answer
without a `cabinet is misconfigured` error. A `403` is correct when the
authorizer refuses the user.

## Step 8: Move the data

The old tables and the version 2 tables must be on the same database connection.
The command reads and writes on `CABINET_CONNECTION`, or on the default
connection when the key is empty. When the app moved cabinet 2 to another
connection, copy the old tables there first.

1. Run the dry run and read every line:

   ```bash
   php artisan cabinet:upgrade --dry-run
   ```

2. Move the rows. The bytes stay where they are:

   ```bash
   php artisan cabinet:upgrade
   ```

3. Move the bytes into the layout of the package and make the variants. Take a
   backup of the disks first:

   ```bash
   php artisan cabinet:upgrade --move
   ```

   The command moves the original file of each entry to
   `{CABINET_DIRECTORY}/{entry id}/original.{ext}` and makes the variants that
   the app declares. It does not move the old Media Library conversions. They
   stay on the old disk. If the app used a custom Media Library path generator,
   check the `path` of the entries that came from media items before this step.

4. Check before you drop the old tables:

   ```bash
   php artisan cabinet:upgrade --dry-run
   ```

   This line must report `0 folders, 0 entries and 0 references would be
   moved.` The command prints a warning for every record that it skipped. Fix
   the warnings, for example a missing fixed folder or a missing morph alias,
   and run the command again.

5. Drop the old cabinet tables:

   ```bash
   php artisan cabinet:upgrade --drop-old
   ```

   The command does not drop the tables while it has skipped records or fixed
   folder candidates. It never drops the Media Library table.

6. Check the result:
   - `php artisan cabinet:variants` reports the variants that are ready.
   - `GET /cabinet/folders?path=` lists the folders and the entries.
   - Open one model that has references. Its cover and its gallery show the same
     entries as in cabinet 1.
   - Compare the counts: `cabinet:directories`, `cabinet:basic_files` and
     `media` of cabinet 1 against `cabinet_folders`, `cabinet_entries` and
     `cabinet_references`.

7. Remove the old code:
   - the Media Library source and the `media` rows that pointed to cabinet
     directories, after the app no longer uses them;
   - the published cabinet 1 migrations;
   - `capevace/cabinet` from the lock file.

## What the command does not do

- It does not guess a fixed folder. It lists the candidate and skips it.
- It does not convert Media Library conversions to variants. `--move` makes the
  variants again from the original.
- It does not delete Media Library rows. The application owns that table.
- It does not keep the old UUIDs as entry IDs. Version 2 uses ULIDs. The entry
  stores its old file in `external_id` as `media:{id}` or `basic:{id}`.
- It skips a reference without a model, a reference to a file that is not an
  entry, and a `local-disk` reference when no entry has the same disk and path.
  It prints a warning for each one. To drop the old tables, delete those rows
  or make entries for the files first.
- It does not change the model type. The morphed class must keep the same type
  string.
- It reads the path of a Media Library item as `{media id}/{file_name}`, the
  default path generator of the Media Library. An app with a custom path
  generator must correct the `path` of those entries before it uses the files.

## Rollback

The old tables stay until `--drop-old`. Without `--move`, the bytes never move,
so the app works with cabinet 1 again when the package and the code go back.
After `--move`, restore the disks and the database from the backups.
