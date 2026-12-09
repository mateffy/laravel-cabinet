<?php

namespace Cabinet\Connectors;

use Cabinet\Added;
use Cabinet\Cabinet;
use Cabinet\Events\RemoteSynced;
use Cabinet\Exceptions\Conflict;
use Cabinet\Exceptions\EntryInUse;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\ExternalInfo;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Jobs\CopyRemoteEntry;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Role;
use Cabinet\Sources\Disk;
use Cabinet\Support\Files;
use Cabinet\Support\Storage;
use Illuminate\Support\Facades\Cache;
use Throwable;

/**
 * The remote system of a connection, seen from cabinet: listing a mount, using a remote file,
 * copying its bytes, applying the sync policy and reading the change feed. As specification
 * sections 9.3 to 9.7.
 */
final class Remote
{
    /** How often the sync copies a failed entry before it stops. */
    public const MAX_ATTEMPTS = 5;

    /** How many bytes of a remote file are kept for the MIME type and the image size. */
    private const HEAD_BYTES = 65536;

    /** How long a listing page is cached, in seconds. */
    private const LISTING_SECONDS = 60;

    /** How long the folder ID of a path is cached, in seconds. */
    private const FOLDER_SECONDS = 86400;

    /** How many pages of a remote folder are read to find the ID of one child folder. */
    private const FOLDER_PAGES = 10;

    /** How long a thumbnail is cached, in seconds. */
    private const THUMBNAIL_SECONDS = 86400;

    // Looking things up.

    /** The entry of the remote item, when one exists. A remote file has at most one entry. */
    public function entryFor(Connection $connection, string $itemId): ?Entry
    {
        return Entry::query()
            ->where('connection_id', $connection->id)
            ->where('external_id', $itemId)
            ->first();
    }

    /** The remote item, or `null` when it does not exist. */
    public function stat(Connection $connection, string $itemId): ?RemoteItem
    {
        return $connection->connector()->stat($connection, $itemId);
    }

    // Listing a mount.

    /**
     * The folders and remote files of a mount, a feed, or a folder inside a mount. The remote
     * folders are `FolderInfo` with `kind` `mount` or `feed`; the files are `RemoteItemData`.
     *
     * @return array{folders: list<array>, remote: list<array>, cursor: string|null}
     */
    public function listing(Connection $connection, FolderPath $path, ?string $cursor = null, ?string $search = null): array
    {
        $connector = $connection->connector();
        $mount = $connection->mountPath();
        $relative = self::relative($path, $mount);
        $segments = $relative === '' ? [] : explode('/', $relative);
        if (count($segments) > 1 && str_starts_with($segments[0], '@')) {
            throw new FolderNotFound($path->value());
        }
        $feed = $segments !== [] && str_starts_with($segments[0], '@') ? substr($segments[0], 1) : null;

        try {
            $page = $this->page($connection, $connector, $mount, $relative, $cursor, $search, $feed);
        } catch (RemoteFailed $error) {
            if ($error->missing) {
                throw new FolderNotFound($path->value());
            }
            throw $error;
        }

        $folders = [];
        if ($relative === '' && $connector instanceof SupportsFeeds) {
            foreach ($connector->feeds() as $name => $label) {
                $folders[] = self::folderInfo($path->child("@{$name}"), $label, 'feed');
            }
        }
        $ids = [];
        foreach ($page->items as $item) {
            if (! $item->folder) {
                $ids[] = $item->id;
            }
        }
        $entries = $ids === [] ? collect() : Entry::query()
            ->where('connection_id', $connection->id)
            ->whereIn('external_id', $ids)
            ->pluck('id', 'external_id');
        $remote = [];
        foreach ($page->items as $item) {
            if ($item->folder) {
                $folders[] = self::folderInfo($path->child($item->name), $item->name, 'mount');
                continue;
            }
            $remote[] = $this->itemData($connection, $item, $entries[$item->id] ?? null);
        }

        if ($search !== null && $search !== '' && ! self::searches($connector, $relative)) {
            $needle = mb_strtolower(FolderPath::trimUnicode($search));
            $folders = array_values(array_filter($folders, fn (array $folder) => str_contains(mb_strtolower($folder['name']), $needle)));
            $remote = array_values(array_filter($remote, fn (array $item) => str_contains(mb_strtolower($item['name']), $needle)));
        }
        usort($folders, fn (array $a, array $b) => strcasecmp($a['name'], $b['name']) ?: strcmp($a['name'], $b['name']));

        return ['folders' => $folders, 'remote' => $remote, 'cursor' => $page->cursor];
    }

    /** What a path inside a mount is: a feed folder or a mount folder. */
    public function kind(Connection $connection, FolderPath $path): string
    {
        foreach ($path->ancestors() as $ancestor) {
            if ($ancestor->equals($connection->mountPath())) {
                return 'mount';
            }
            if (str_starts_with($ancestor->name(), '@')) {
                return 'feed';
            }
        }

        return 'mount';
    }

    /** Whether the connector's own search answers for this folder. */
    private static function searches(Connector $connector, string $relative): bool
    {
        return $relative === '' && $connector instanceof SupportsSearch;
    }

    /** A `FolderInfo` of a remote folder. Mounts and feeds are read-only. */
    private static function folderInfo(FolderPath $path, string $label, string $kind): array
    {
        return [
            'path' => $path->value(),
            'name' => $path->name(),
            'label' => $label,
            'kind' => $kind,
            'editable' => false,
        ];
    }

    /** A remote file as the HTTP API gives it: `RemoteItemData`. */
    private function itemData(Connection $connection, RemoteItem $item, ?string $entryId): array
    {
        return [
            ...$item->toArray(),
            'connection' => $connection->id,
            'thumbnail_url' => $item->folder ? null : $connection->thumbnailUrl($item->id),
            'entry_id' => $entryId,
        ];
    }

    /**
     * One page of a folder or a feed. A listing page is cached for 60 seconds per connection,
     * folder and cursor; a search is not cached.
     */
    private function page(Connection $connection, Connector $connector, FolderPath $mount, string $relative, ?string $cursor, ?string $search, ?string $feed): RemotePage
    {
        if ($feed !== null) {
            if (! $connector instanceof SupportsFeeds) {
                return new RemotePage;
            }

            return $this->remember($connection, "feed.{$relative}", $cursor, fn () => $connector->feed($connection, $feed, $cursor));
        }
        if ($search !== null && $search !== '' && $relative === '' && $connector instanceof SupportsSearch) {
            return $connector->search($connection, $search, $cursor);
        }

        return $this->remember($connection, "list.{$relative}", $cursor, function () use ($connection, $connector, $mount, $relative, $cursor) {
            $folder = $connector instanceof UsesFolderIds ? $this->folderId($connection, $mount, $relative) : $relative;

            return $connector->list($connection, $folder, $cursor);
        });
    }

    /**
     * The remote folder ID of a path below the mount, from the cache, or by walking down from the
     * mount root when the cache lost it. As specification section 9.3.
     */
    private function folderId(Connection $connection, FolderPath $mount, string $relative): ?string
    {
        if ($relative === '') {
            return null;
        }
        $connector = $connection->connector();
        $id = null;
        $path = $mount;
        foreach (explode('/', $relative) as $segment) {
            $path = $path->child($segment);
            $cached = Cache::get(self::folderKey($connection, $path));
            if (is_string($cached)) {
                $id = $cached;
                continue;
            }
            $found = null;
            $cursor = null;
            $pages = 0;
            do {
                $parent = self::relative($path->parent() ?? FolderPath::root(), $mount);
                $page = $this->remember($connection, "list.{$parent}", $cursor, fn () => $connector->list($connection, $id, $cursor));
                foreach ($page->items as $item) {
                    if ($item->folder && $item->name === $segment) {
                        $found = $item->id;
                        break;
                    }
                }
                $cursor = $page->cursor;
            } while ($found === null && $cursor !== null && ++$pages < self::FOLDER_PAGES);
            if ($found === null) {
                throw new FolderNotFound($path->value());
            }
            $id = $found;
            Cache::put(self::folderKey($connection, $path), $id, self::FOLDER_SECONDS);
        }

        return $id;
    }

    private static function folderKey(Connection $connection, FolderPath $path): string
    {
        return "cabinet:connections:{$connection->id}:folder:{$path->value()}";
    }

    /** @param  callable(): RemotePage  $fetch */
    private function remember(Connection $connection, string $relative, ?string $cursor, callable $fetch): RemotePage
    {
        $key = "cabinet.connection.{$connection->id}.page.".sha1($relative.'|'.($cursor ?? ''));

        return Cache::remember($key, self::LISTING_SECONDS, $fetch);
    }

    /** A thumbnail, cached for one day. */
    public function thumbnail(Connection $connection, string $itemId, int $size): ?RemoteThumbnail
    {
        $connector = $connection->connector();
        if (! $connector instanceof SupportsThumbnails) {
            return null;
        }
        $key = "cabinet:connections:{$connection->id}:thumbnail:{$itemId}:{$size}";

        return Cache::remember($key, self::THUMBNAIL_SECONDS, fn () => $connector->thumbnail($connection, $itemId, $size));
    }

    // Using a remote file.

    /**
     * Makes the entry of a remote file, or gives the one that exists. The entry starts `pending`;
     * {@see CopyRemoteEntry} copies its bytes.
     */
    public function use(Connection $connection, string $itemId, ?FolderPath $target = null): Added
    {
        $existing = $this->entryFor($connection, $itemId);
        if ($existing !== null) {
            return new Added($existing);
        }
        $target ??= $connection->mountPath();
        $mount = $connection->mountPath();
        if (! $target->equals($mount) && ! $target->isWithin($mount)) {
            throw new Rejected("`{$target->value()}` isn't inside the mount `{$mount->value()}`");
        }
        $target = $target->writable();
        $item = $connection->connector()->stat($connection, $itemId) ?? throw new Rejected("no remote file `{$itemId}`");
        if ($item->folder) {
            throw new Rejected("no remote file `{$itemId}`");
        }
        $info = new ExternalInfo(
            title: $item->name,
            thumbnail: $connection->thumbnailUrl($item->id),
            url: $item->webUrl,
        );
        $added = Folder::at($target)->addRemote($connection, $item, $info);
        CopyRemoteEntry::dispatch($added->entry);

        return $added;
    }

    /** Copies the bytes of a remote entry to its disk, and makes the variants. */
    public function copy(Entry $entry): void
    {
        $connection = $entry->connection;
        if ($connection === null || $entry->external_id === null) {
            return;
        }
        try {
            $connector = $connection->connector();
            $item = $connector->stat($connection, $entry->external_id);
            if ($item === null) {
                $this->applyChange($entry, 'deleted');

                return;
            }
            $this->store($entry, $connection, $connector, $item);
        } catch (RemoteFailed $error) {
            if ($error->authentication) {
                $connection->markFailed($error->getMessage());
            }
            $entry->markFailed($error->getMessage());
        } catch (Throwable $error) {
            report($error);
            $entry->markFailed($error->getMessage());
        }
    }

    /**
     * Reads the bytes, checks the size while it reads, and stores the file with the layout of
     * section 6. The MIME type, the size, the checksum and the kind come from the bytes.
     */
    private function store(Entry $entry, Connection $connection, Connector $connector, RemoteItem $item): void
    {
        $stream = $connector->read($connection, $item->id);
        if (! is_resource($stream)) {
            throw new RemoteFailed("the connector `{$connector->name()}` did not give a stream for `{$item->id}`");
        }
        $max = self::maxBytes();
        $head = '';
        $size = 0;
        $hash = hash_init('sha256');
        $temp = fopen('php://temp/maxmemory:'.(2 * 1024 * 1024), 'w+b');
        if ($temp === false) {
            // A PHP-level failure of a temporary stream; no test can make it fail.
            throw new RemoteFailed('cabinet could not open a temporary file');
        }
        try {
            while (! feof($stream)) {
                $chunk = fread($stream, 262144);
                if ($chunk === false || $chunk === '') {
                    break;
                }
                $size += strlen($chunk);
                if ($size > $max) {
                    throw new RemoteFailed('this remote file is larger than CABINET_REMOTE_MAX_MEGABYTES ('.intdiv($max, 1048576).' MB)');
                }
                if (strlen($head) < self::HEAD_BYTES) {
                    $head .= substr($chunk, 0, self::HEAD_BYTES - strlen($head));
                }
                hash_update($hash, $chunk);
                fwrite($temp, $chunk);
            }
            rewind($temp);
            if ($item->size !== null && $item->size !== $size) {
                throw new RemoteFailed("the remote file changed while copying: {$size} bytes, not {$item->size}");
            }
            $name = $item->name === '' ? basename($item->id) : $item->name;
            $mime = Files::mimeOf($head, $name);
            $kind = app(Cabinet::class)->kindOf($mime, $name);
            if ($item->kind !== Kind::Other && $kind !== $item->kind) {
                throw new RemoteFailed("the remote file is {$kind->value}, not {$item->kind->value}");
            }
            $entry->disk = Storage::diskNameFor($entry->folderPath());
            $path = Storage::pathFor($entry, 'original.'.Files::storedExtension($name, $mime));
            $disk = Storage::disk((string) $entry->disk);
            // A copy that fails halfway leaves the copy that cabinet already has alone.
            $partial = $path.'.part';
            if (! $disk->writeStream($partial, $temp)) {
                throw new RemoteFailed("cabinet could not write `{$partial}` on the disk `{$entry->disk}`");
            }
            $disk->move($partial, $path);
            $entry->path = $path;
            $metadata = $entry->metadata ?? [];
            unset($metadata['error']);
            if ($kind === Kind::Image) {
                $dimensions = @getimagesizefromstring($head);
                if (is_array($dimensions) && $dimensions[0] > 0) {
                    $metadata['width'] = $dimensions[0];
                    $metadata['height'] = $dimensions[1];
                }
            }
            $entry->kind = $kind;
            $entry->mime = $mime;
            $entry->size = $size;
            $entry->checksum = hash_final($hash);
            $entry->metadata = $metadata;
            $entry->synced_at = now();
            $entry->sync_state = 'ready';
            $entry->save();
            foreach (Folder::at($entry->folder)->rules()->variants as $variant) {
                $entry->makeVariant($variant);
            }
        } catch (Throwable $error) {
            if (isset($partial) && isset($disk) && $disk->exists($partial)) {
                $disk->delete($partial);
            }
            throw $error;
        } finally {
            if (is_resource($stream)) {
                fclose($stream);
            }
            if (is_resource($temp)) {
                fclose($temp);
            }
        }
    }

    /** Makes a local entry from a remote entry: `source` `disk`, no connection, no sync. */
    public function copyToCabinet(Entry $entry, FolderPath $folder): Entry
    {
        if (! $entry->hasBytes()) {
            $this->copy($entry);
        }
        if (! $entry->hasBytes()) {
            throw new Conflict("`{$entry->name}` has no copy yet");
        }

        return $entry->duplicateTo($folder);
    }

    /** Makes a remote entry a local entry. Its bytes are copied first when it has none. */
    public function detach(Entry $entry): void
    {
        if (! $entry->hasBytes()) {
            $this->copy($entry);
        }
        if (! $entry->hasBytes()) {
            throw new RemoteFailed("cabinet could not copy the remote file `{$entry->name}` before detaching it");
        }
        $entry->source = Disk::NAME;
        $entry->external_id = null;
        $entry->connection_id = null;
        $entry->version = null;
        $entry->sync_state = null;
        $entry->synced_at = null;
        $entry->policy = null;
        $entry->save();
        event(new RemoteSynced($entry, 'detached'));
    }

    // The sync.

    /**
     * Applies one change to a remote entry: `updated`, `missing`, `detached` or `deleted`, with
     * the policy of the entry or of its connection.
     */
    public function applyChange(Entry $entry, string $change, ?RemoteItem $item = null): void
    {
        $policy = SyncPolicy::of($entry);
        if ($change === 'updated') {
            $this->onUpdated($entry, $item, $policy);

            return;
        }
        $this->onDeleted($entry, $policy);
    }

    private function onUpdated(Entry $entry, ?RemoteItem $item, SyncPolicy $policy): void
    {
        if ($policy->onChange === SyncPolicy::KEEP) {
            return;
        }
        if ($item !== null && $item->version !== null && $item->version === $entry->version && $entry->sync_state === 'ready') {
            return;
        }
        if ($item !== null) {
            $metadata = $entry->metadata ?? [];
            $metadata['info'] = $entry->info()
                ->with(title: $item->name, thumbnail: $entry->connection?->thumbnailUrl($item->id), url: $item->webUrl)
                ->toArray();
            $entry->metadata = $metadata;
            $entry->version = $item->version;
        }
        $entry->sync_state = 'pending';
        $entry->save();
        if ($item === null) {
            return;
        }
        $this->copy($entry);
        $entry->refresh();
        if ($entry->sync_state === 'ready') {
            event(new RemoteSynced($entry, 'updated'));
        }
    }

    private function onDeleted(Entry $entry, SyncPolicy $policy): void
    {
        switch ($policy->onDelete) {
            case SyncPolicy::DETACH:
                $this->detach($entry);

                return;
            case SyncPolicy::DELETE:
                try {
                    Role::checkRestrict([$entry]);
                } catch (EntryInUse) {
                    $entry->markMissing();
                    event(new RemoteSynced($entry, 'missing'));

                    return;
                }
                $entry->delete();
                event(new RemoteSynced($entry, 'deleted'));

                return;
            default:
                $entry->markMissing();
                event(new RemoteSynced($entry, 'missing'));
        }
    }

    /**
     * Reads the changes of one connection and applies the policy: the change feed for a connector
     * with `changes`, else `stat` of each entry in batches of 100. Stores the new cursor.
     */
    public function sync(Connection $connection): void
    {
        $connector = $connection->connector();
        try {
            if ($connector instanceof SupportsChanges && in_array(Capability::Changes, $connector->capabilities(), true)) {
                $this->syncChanges($connection, $connector);
            } else {
                $this->syncStats($connection, $connector);
            }
            $connection->state = 'active';
            $connection->error = null;
            $connection->synced_at = now();
            $connection->save();
        } catch (RemoteFailed $error) {
            if ($error->authentication) {
                $connection->markFailed($error->getMessage());

                return;
            }
            throw $error;
        }
    }

    private function syncChanges(Connection $connection, SupportsChanges $connector): void
    {
        $changes = $connector->changes($connection, $connection->cursor);
        foreach ($changes->changed as $item) {
            $entry = $this->entryFor($connection, $item->id);
            if ($entry === null || ($item->version !== null && $item->version === $entry->version && $entry->sync_state === 'ready')) {
                continue;
            }
            $this->applyChange($entry, 'updated', $item);
        }
        foreach ($changes->deleted as $id) {
            $entry = $this->entryFor($connection, $id);
            if ($entry !== null) {
                $this->applyChange($entry, 'deleted');
            }
        }
        if ($changes->cursor !== null) {
            $connection->cursor = $changes->cursor;
            $connection->save();
        }
    }

    private function syncStats(Connection $connection, Connector $connector): void
    {
        Entry::query()
            ->where('connection_id', $connection->id)
            ->orderBy('id')
            ->chunkById(100, function ($entries) use ($connection, $connector) {
                foreach ($entries as $entry) {
                    $item = $connector->stat($connection, (string) $entry->external_id);
                    if ($item === null) {
                        $this->applyChange($entry, 'deleted');
                    } elseif ($item->version !== null && $item->version !== $entry->version) {
                        $this->applyChange($entry, 'updated', $item);
                    }
                }
            });
    }

    /**
     * Copies the entries in `pending`, and tries the `failed` ones with fewer than 5 attempts
     * again. One connection, or every active one.
     */
    public function copyPending(?Connection $connection = null): int
    {
        $copied = 0;
        foreach ($this->pendingQuery($connection)->where('sync_state', 'pending')->orderBy('id')->get() as $entry) {
            $this->copy($entry);
            $copied++;
        }
        foreach ($this->pendingQuery($connection)->where('sync_state', 'failed')->orderBy('id')->get() as $entry) {
            if (((int) ($entry->metadata['error']['attempts'] ?? 0)) < self::MAX_ATTEMPTS) {
                $this->copy($entry);
                $copied++;
            }
        }

        return $copied;
    }

    /** @return \Illuminate\Database\Eloquent\Builder<Entry> */
    private function pendingQuery(?Connection $connection)
    {
        $query = Entry::query()
            ->whereNotNull('connection_id')
            ->whereHas('connection', fn ($builder) => $builder->where('state', 'active'));
        if ($connection !== null) {
            $query->where('connection_id', $connection->id);
        }

        return $query;
    }

    // Helpers.

    /** The path relative to the mount, `''` at the mount root. */
    private static function relative(FolderPath $path, FolderPath $mount): string
    {
        if ($path->equals($mount)) {
            return '';
        }

        return $mount->isRoot() ? $path->value() : substr($path->value(), strlen($mount->value()) + 1);
    }

    private static function maxBytes(): int
    {
        return (int) config('cabinet.remote_max_megabytes', 100) * 1048576;
    }
}
