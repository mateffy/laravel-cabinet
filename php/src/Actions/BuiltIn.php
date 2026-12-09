<?php

namespace Cabinet\Actions;

use Cabinet\Action;
use Cabinet\Cabinet;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\SyncPolicy;
use Cabinet\Exceptions\Rejected;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Models\Entry;
use Cabinet\Role;
use Cabinet\Sources\Disk;
use Illuminate\Contracts\Auth\Authenticatable;
use Illuminate\Database\Eloquent\Collection;

/**
 * The built-in server actions: `download`, `rename`, `move`, `duplicate` and `delete`, as the
 * Rust reference `built_in` in `src/actions.rs`, and `refresh` for source items and records.
 * Each one also asks the authorizer for the action that it does, such as `Delete`. An app can
 * remove or replace them by name. `copy-to-cabinet` and `detach` come with the connectors.
 */
final class BuiltIn
{
    /** @return list<ServerAction> */
    public static function actions(): array
    {
        return [
            ServerAction::make('download', 'Download')->icon('download')->sources([Disk::NAME])
                ->handle(self::download(...)),
            ServerAction::make('rename', 'Rename')->icon('rename')
                ->input([ActionInput::text('name', 'Name')])
                ->handle(self::rename(...)),
            ServerAction::make('move', 'Move')->icon('move')->many()
                ->input([ActionInput::folder('folder', 'Folder')])
                ->handle(self::move(...)),
            ServerAction::make('duplicate', 'Duplicate')->icon('duplicate')->many()
                ->input([ActionInput::folder('folder', 'Folder')])
                ->handle(self::duplicate(...)),
            ServerAction::make('delete', 'Delete')->icon('trash')->many()
                ->confirm('Delete the selected entries?')->danger()
                ->handle(self::delete(...)),
            ServerAction::make('refresh', 'Refresh')->icon('refresh')->many()
                ->sources(fn () => array_values(array_unique([
                    ...array_diff(array_keys(app(Cabinet::class)->sources()), [Disk::NAME]),
                    ...array_keys(app(Cabinet::class)->connectors()),
                ])))
                ->handle(self::refresh(...)),
            ServerAction::make('copy-to-cabinet', 'Copy to cabinet')->icon('copy')->many()
                ->sources(fn () => array_keys(app(Cabinet::class)->connectors()))
                ->input([ActionInput::folder('folder', 'Folder')])
                ->handle(self::copyToCabinet(...)),
            ServerAction::make('detach', 'Detach')->icon('detach')->many()
                ->sources(fn () => array_keys(app(Cabinet::class)->connectors()))
                ->confirm('Turn these remote files into local files?')
                ->handle(self::detach(...)),
        ];
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function download(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        $entry = self::one($entries);
        Access::check($user, Action::View, $entry->folderPath(), $entry);

        return ActionResult::make()->download($entry->downloadUrl());
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function rename(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        $entry = self::one($entries);
        Access::check($user, Action::Update, $entry->folderPath(), $entry);
        $name = self::text($input, 'name') ?? throw new Rejected('give a name');

        return ActionResult::make()->refresh()->entries([$entry->rename($name)]);
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function move(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        $folder = FolderPath::parse(self::text($input, 'folder') ?? '');
        $moved = [];
        foreach ($entries as $entry) {
            Access::check($user, Action::Update, $entry->folderPath(), $entry);
            Access::check($user, Action::Create, $folder, $entry);
            $moved[] = $entry->moveTo($folder);
        }

        return ActionResult::make()->refresh()->entries($moved);
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function duplicate(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        $made = [];
        foreach ($entries as $entry) {
            $given = self::text($input, 'folder');
            $folder = $given === null ? $entry->folderPath() : FolderPath::parse($given);
            Access::check($user, Action::View, $entry->folderPath(), $entry);
            Access::check($user, Action::Create, $folder);
            $made[] = $entry->duplicateTo($folder);
        }

        return ActionResult::make()->refresh()->entries($made);
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function delete(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        foreach ($entries as $entry) {
            Access::check($user, Action::Delete, $entry->folderPath(), $entry);
        }
        Role::checkRestrict($entries);
        foreach ($entries as $entry) {
            $entry->delete();
        }

        return ActionResult::make()->refresh();
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function refresh(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        foreach ($entries as $entry) {
            Access::check($user, Action::Update, $entry->folderPath(), $entry);
        }
        $remote = app(Remote::class);
        $changed = [];
        foreach ($entries as $entry) {
            if (! $entry->isRemote()) {
                $entry->refreshInfo();
                $changed[] = $entry;
                continue;
            }
            $connection = $entry->connection;
            $item = $connection === null || $entry->external_id === null ? null : $remote->stat($connection, $entry->external_id);
            if ($item === null) {
                $remote->applyChange($entry, 'deleted');
                continue;
            }
            if ($item->version !== null && $item->version === $entry->version) {
                continue;
            }
            if (SyncPolicy::of($entry)->onChange === SyncPolicy::KEEP) {
                continue;
            }
            $remote->applyChange($entry, 'updated', $item);
            $changed[] = $entry;
        }

        return ActionResult::make()->refresh()->entries($changed);
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function copyToCabinet(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        $folder = FolderPath::parse(self::text($input, 'folder') ?? '');
        $made = [];
        foreach ($entries as $entry) {
            Access::check($user, Action::View, $entry->folderPath(), $entry);
            Access::check($user, Action::Create, $folder, $entry);
            $made[] = app(Remote::class)->copyToCabinet($entry, $folder);
        }

        return ActionResult::make()->refresh()->entries($made);
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function detach(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        $remote = app(Remote::class);
        foreach ($entries as $entry) {
            Access::check($user, Action::Update, $entry->folderPath(), $entry);
            $remote->detach($entry);
        }

        return ActionResult::make()->refresh()->entries($entries);
    }

    /** @param  Collection<int, Entry>  $entries */
    private static function one(Collection $entries): Entry
    {
        return $entries->first() ?? throw new Rejected('choose at least one entry');
    }

    /** The trimmed text input `key`, or `null` when it is missing or empty. */
    public static function text(array $input, string $key): ?string
    {
        $value = $input[$key] ?? null;
        if (! is_string($value)) {
            return null;
        }
        $value = trim($value);

        return $value === '' ? null : $value;
    }
}
