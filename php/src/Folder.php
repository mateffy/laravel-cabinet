<?php

namespace Cabinet;

use BackedEnum;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Events\Added as AddedEvent;
use Cabinet\Events\Adding;
use Cabinet\Events\BeforeEvent;
use Cabinet\Events\FolderCreated;
use Cabinet\Events\FolderDeleted;
use Cabinet\Events\FolderUpdated;
use Cabinet\Exceptions\Conflict;
use Cabinet\Exceptions\ConnectionNotFound;
use Cabinet\Exceptions\FixedFolder;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Models\Entry;
use Cabinet\Models\Folder as FolderRow;
use Cabinet\Models\Connection;
use Cabinet\Sources\Source;
use Cabinet\Support\Files;
use Cabinet\Support\Storage;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\UploadedFile;
use InvalidArgumentException;
use JsonSerializable;
use Stringable;
use Throwable;

/**
 * A folder, by path. Making one is free: nothing is stored until something is added to it, or
 * until it is created as an empty user folder. As the Rust reference `src/folder.rs`.
 */
final class Folder implements JsonSerializable, Stringable
{
    private function __construct(private FolderPath $path) {}

    public static function at(self|FolderPath|string $path): self
    {
        return match (true) {
            $path instanceof self => new self($path->path),
            $path instanceof FolderPath => new self($path),
            default => new self(FolderPath::parse($path)),
        };
    }

    public static function root(): self
    {
        return new self(FolderPath::root());
    }

    public function path(): FolderPath
    {
        return $this->path;
    }

    /** The folder `name` inside this one. Nothing is stored. */
    public function folder(string|int $name): self
    {
        return new self($this->path->child($name));
    }

    /** What the folder holds, as the browser shows it: the JSON `Listing`. */
    public function list(?string $search = null): array
    {
        return Listing::of($this->path, $search);
    }

    /** @return Collection<int, Entry> */
    public function entries(): Collection
    {
        return Entry::query()->inFolder($this->path)->ordered()->get();
    }

    /** The first entry, such as the one image of a `single` folder. */
    public function first(): ?Entry
    {
        return Entry::query()->inFolder($this->path)->ordered()->first();
    }

    /** The URL of `variant` of the image of the first entry. */
    public function firstUrl(BackedEnum|string $variant): ?string
    {
        return $this->first()?->url($variant);
    }

    /**
     * The rules of this folder: those of the nearest fixed folder at or above it, or of the
     * connection of a mount, narrowed by the rules of the user folders below it, in path order.
     */
    public function rules(): Rules
    {
        $connection = Connection::forPath($this->path);
        if ($connection !== null) {
            $mount = $connection->mountPath();
            $below = array_filter($this->path->ancestors(), fn (FolderPath $path) => $path->isWithin($mount));

            return $this->narrow($connection->rules(), $below);
        }
        $structure = app(Cabinet::class)->structure();
        $fixed = $structure->fixedFolderOf($this->path);
        $below = array_filter(
            $this->path->ancestors(),
            fn (FolderPath $path) => $fixed === null || strlen($path->value()) > strlen($fixed[0]->value()),
        );

        return $this->narrow($fixed[1]->rules ?? new Rules, $below);
    }

    /**
     * `$rules`, narrowed by the stored rules of `$below`, in path order.
     *
     * @param  array<FolderPath>  $below
     */
    private function narrow(Rules $rules, array $below): Rules
    {
        if ($below === []) {
            return $rules;
        }
        $rows = FolderRow::query()->whereIn('path', array_map(fn (FolderPath $path) => $path->value(), $below))->get();
        $rows = $rows->sortBy(fn (FolderRow $row) => strlen($row->path));
        foreach ($rows as $row) {
            $own = $row->ownRules();
            if ($own !== null) {
                $rules = $rules->narrow($own);
            }
        }

        return $rules;
    }

    /** Checks that this folder accepts `candidate`: the rules, then the custom check of the fixed folder. */
    public function check(Candidate $candidate): void
    {
        $refusal = $this->rules()->refusal($candidate->kind, $candidate->source, $candidate->size);
        if ($refusal === null) {
            $refusal = $this->customRefusal($candidate);
        }
        if ($refusal !== null) {
            throw new Rejected($refusal);
        }
    }

    private function customRefusal(Candidate $candidate): ?string
    {
        $fixed = app(Cabinet::class)->structure()->fixedFolderOf($this->path);
        $rule = $fixed[1]->validate ?? null;

        return $rule === null ? null : app($rule)->check($candidate);
    }

    /** Whether code declares this folder, so that users cannot rename, move or delete it. */
    public function isFixed(): bool
    {
        return app(Cabinet::class)->structure()->fixed($this->path) !== null;
    }

    /** Whether a user folder is stored at this path. */
    public function exists(): bool
    {
        return FolderRow::query()->whereKey($this->path->value())->exists();
    }

    /** Creates the empty user folder `name` inside this one, with rules of its own that narrow the rules it inherits. */
    public function create(string $name, ?Rules $rules = null): self
    {
        $name = FolderPath::checkFolderName($name);
        $path = $this->path->writable()->join($name);
        self::assertNotMount($path);
        if (app(Cabinet::class)->structure()->fixed($path) !== null || self::at($path)->exists()) {
            throw new Conflict("a folder `{$path}` already exists");
        }
        self::index($this->path);
        FolderRow::query()->create([
            'path' => $path->value(),
            'parent' => $this->path->value(),
            'name' => $name,
            'rules' => $rules?->toArray(),
        ]);
        event(new FolderCreated($path));

        return new self($path);
    }

    /** Renames this user folder. Everything inside moves with it. */
    public function rename(string $name): self
    {
        $name = FolderPath::checkFolderName($name);

        return $this->relocate(($this->path->parent() ?? FolderPath::root())->join($name));
    }

    /** Moves this user folder into `parent`. Everything inside moves with it. */
    public function moveTo(self|FolderPath|string $parent): self
    {
        return $this->relocate(self::at($parent)->path->join($this->path->name()));
    }

    private function relocate(FolderPath $target): self
    {
        if ($target->equals($this->path)) {
            return $this;
        }
        $target->writable();
        $structure = app(Cabinet::class)->structure();
        if ($structure->fixed($this->path) !== null) {
            throw new FixedFolder($this->path->value());
        }
        if (! $this->exists()) {
            throw new FolderNotFound($this->path->value());
        }
        if ($target->isWithin($this->path)) {
            throw new Conflict("a folder can't move into itself");
        }
        self::assertNotMount($target);
        if ($structure->fixed($target) !== null || self::at($target)->exists()) {
            throw new Conflict("a folder `{$target}` already exists");
        }
        $parent = $target->parent() ?? FolderPath::root();
        (new self($parent))->checkMovingContents($this->path);
        self::index($parent);

        $from = $this->path;
        $folders = FolderRow::query()->where(fn ($query) => self::within($query, 'path', $from))->pluck('path');
        $entries = Entry::query()->where(fn ($query) => self::within($query, 'folder', $from))->pluck('folder', 'id');
        $now = time();

        Entry::query()->getConnection()->transaction(function () use ($folders, $entries, $from, $target, $now) {
            foreach ($folders as $old) {
                $new = FolderPath::parse($old)->rebase($from, $target);
                FolderRow::query()->whereKey($old)->toBase()->update([
                    'path' => $new->value(),
                    'parent' => ($new->parent() ?? FolderPath::root())->value(),
                    'name' => $new->name(),
                    'updated_at' => $now,
                ]);
            }
            foreach ($entries as $id => $folder) {
                Entry::query()->whereKey($id)->toBase()->update([
                    'folder' => FolderPath::parse($folder)->rebase($from, $target)->value(),
                    'updated_at' => $now,
                ]);
            }
        });
        $this->path = $target;
        event(new FolderUpdated($from, $target));

        return $this;
    }

    /** Moving `source` here would put its entries under the rules of this folder: check them. */
    private function checkMovingContents(FolderPath $source): void
    {
        $rules = $this->rules();
        if ($rules->isEmpty()) {
            return;
        }
        $inside = Entry::query()->where(fn ($query) => self::within($query, 'folder', $source))->ordered()->get();
        foreach ($inside as $entry) {
            $refusal = $rules->refusal($entry->kind, $entry->source, $entry->bytesSize());
            if ($refusal !== null) {
                throw new Rejected("`{$entry->name}`: {$refusal}");
            }
        }
    }

    /** Deletes this user folder and everything inside it. For a fixed folder or a model folder, use `clear()`. */
    public function delete(): void
    {
        if ($this->isFixed()) {
            throw new FixedFolder($this->path->value());
        }
        self::assertNotMount($this->path);
        $this->clearRecursive();
        FolderRow::query()->where(fn ($query) => self::within($query, 'path', $this->path))->delete();
        event(new FolderDeleted($this->path));
    }

    /** Deletes the entries in this folder, but not its folders. */
    public function clear(): void
    {
        $entries = $this->entries();
        $entries->each(fn (Entry $entry) => $entry->assertDeletable());
        $entries->each(fn (Entry $entry) => $entry->delete());
    }

    /** Deletes every entry in this folder and inside it, and the user folders inside it. */
    public function clearRecursive(): void
    {
        $inside = $this->path->isRoot()
            ? Entry::query()->get()
            : Entry::query()->where(fn ($query) => self::within($query, 'folder', $this->path))->get();
        $inside->each(fn (Entry $entry) => $entry->assertDeletable());
        $inside->each(fn (Entry $entry) => $entry->delete());
        if (! $this->path->isRoot()) {
            self::inside(FolderRow::query(), 'path', $this->path)->delete();
        }
    }

    // Adding.

    /** Adds `contents` at the end of the folder, when its rules accept it. */
    public function add(Contents $contents): Added
    {
        self::assertNotMount($this->path);
        $cabinet = app(Cabinet::class);

        return match ($contents->type) {
            'upload' => $this->addFile(
                Files::cleanName($contents->name ?? $contents->upload->getClientOriginalName()),
                (string) file_get_contents($contents->upload->getRealPath(), length: 16),
                (int) $contents->upload->getSize(),
                fn (Entry $entry) => Storage::disk($entry->disk)->putFileAs(dirname($entry->path), $contents->upload, basename($entry->path)),
                hash_file('sha256', $contents->upload->getRealPath()),
                fn () => @getimagesize($contents->upload->getRealPath()),
            ),
            'bytes' => $this->addFile(
                Files::cleanName((string) $contents->name),
                substr((string) $contents->bytes, 0, 16),
                strlen((string) $contents->bytes),
                fn (Entry $entry) => Storage::disk($entry->disk)->put($entry->path, (string) $contents->bytes),
                hash('sha256', (string) $contents->bytes),
                fn () => @getimagesizefromstring((string) $contents->bytes),
            ),
            'url' => $this->addExternalItem(...$cabinet->sourceForUrl((string) $contents->url), name: $contents->name),
            'external' => $this->addExternalItem($cabinet->sourceNamed((string) $contents->source), (string) $contents->id, $contents->name, check: true),
            'record' => $this->addRecordItem(self::placeable($contents->record)),
            default => throw new InvalidArgumentException("unknown contents `{$contents->type}`"),
        };
    }

    /** Adds an upload. */
    public function addUpload(UploadedFile $file, ?string $name = null): Entry
    {
        return $this->add(Contents::upload($file, $name))->entry;
    }

    /** Adds `bytes` as the file `name`. */
    public function addBytes(string $name, string $bytes): Entry
    {
        return $this->add(Contents::bytes($name, $bytes))->entry;
    }

    /** Adds a URL or URI that a registered source recognizes, such as a YouTube link. */
    public function addUrl(string $url, ?string $name = null): Entry
    {
        return $this->add(Contents::url($url, $name))->entry;
    }

    /** Adds the item `id` of a source, such as `addExternal('youtube', 'dQw4w9WgXcQ')`. */
    public function addExternal(Source|string $source, string $id, ?string $name = null): Entry
    {
        return $this->add(Contents::external($source instanceof Source ? $source->name() : $source, $id, $name))->entry;
    }

    /**
     * Adds a remote file as an entry with `sync_state` `pending`. The copy job, or `cabinet:sync`,
     * copies the bytes later. A remote file is the only thing that a mount accepts.
     */
    public function addRemote(Connection $connection, RemoteItem $item, ExternalInfo $info): Added
    {
        $this->path->writable();

        return $this->insert(
            Files::cleanName($item->name === '' ? $item->id : $item->name),
            $item->kind,
            $connection->connector,
            $item->size,
            $item->mime,
            ['info' => $info->toArray()],
            function (Entry $entry) use ($connection, $item) {
                $entry->external_id = $item->id;
                $entry->connection_id = $connection->id;
                $entry->version = $item->version;
                $entry->sync_state = 'pending';
            },
        );
    }

    /**
     * Uses a remote file: gives the entry of the item, or makes one in this folder and queues the
     * copy of its bytes. As specification section 9.4.
     */
    public function useRemote(Connection|string $connection, string $itemId): Entry
    {
        if (is_string($connection)) {
            $connection = Connection::query()->find($connection) ?? throw new ConnectionNotFound($connection);
        }

        return app(Remote::class)->use($connection, $itemId, $this->path)->entry;
    }

    /** Places a model of the app in this folder. */
    public function addRecord(Model&Placeable $model): Entry
    {
        return $this->add(Contents::record($model))->entry;
    }

    private function addFile(string $name, string $head, int $size, \Closure $store, string $checksum, \Closure $dimensions): Added
    {
        $mime = Files::mimeOf($head, $name);
        $kind = app(Cabinet::class)->kindOf($mime, $name);

        return $this->insert($name, $kind, Sources\Disk::NAME, $size, $mime, [], function (Entry $entry) use ($name, $mime, $size, $store, $checksum, $kind, $dimensions) {
            $entry->disk = Storage::diskNameFor($entry->folderPath());
            $entry->path = Storage::pathFor($entry, 'original.'.Files::storedExtension($name, $mime));
            $entry->mime = $mime;
            $entry->size = $size;
            $entry->checksum = $checksum;
            if ($store($entry) === false) {
                throw new \RuntimeException("cabinet could not write `{$entry->path}` on the disk `{$entry->disk}`");
            }
            if ($kind === Kind::Image) {
                $size = $dimensions();
                if (is_array($size) && $size[0] > 0) {
                    $entry->metadata = [...$entry->metadata ?? [], 'width' => $size[0], 'height' => $size[1]];
                }
            }
        });
    }

    private function addExternalItem(Source $source, string $id, ?string $name = null, bool $check = false): Added
    {
        if ($check && ! $source->isValidId($id)) {
            throw new Rejected("`{$id}` isn't an ID of {$source->name()}");
        }
        $kind = $source->kind($id);
        $this->check(new Candidate($this->path, $name ?? $id, $kind, $source->name()));
        try {
            $info = $source->resolve($id);
        } catch (Throwable $error) {
            report($error);
            $info = new ExternalInfo;
        }
        $title = $name ?? $info->title;
        $name = $title === null ? $id : Files::titleName($title);

        return $this->insert($name, $kind, $source->name(), null, null, ['info' => $info->toArray()], function (Entry $entry) use ($id) {
            $entry->external_id = $id;
        });
    }

    /** The record of `$contents`: `Contents::record()` is the only way to set it, and it takes a placeable model. */
    private static function placeable(?Model $model): Model&Placeable
    {
        /** @var Model&Placeable $record */
        $record = $model;

        return $record;
    }

    private function addRecordItem(Model&Placeable $model): Added
    {
        $type = $model->getMorphClass();
        if ($type === $model::class) {
            throw new InvalidArgumentException(sprintf('the model `%s` has no morph alias; add it to `Relation::enforceMorphMap([...])`', $model::class));
        }
        $this->check(new Candidate($this->path, $model->recordTitle(), Kind::Record, Sources\Record::NAME));
        $info = ['title' => $model->recordTitle(), 'url' => $model->recordUrl()];

        return $this->insert(Files::titleName($model->recordTitle()), Kind::Record, Sources\Record::NAME, null, null, ['info' => $info], function (Entry $entry) use ($type, $model) {
            $entry->record_type = $type;
            $entry->record_key = $model->recordKey();
        });
    }

    /**
     * Asks the listeners of `Adding`, checks the rules of the folder that they leave, makes the
     * entry with `fill`, and drops the other entries of a `single` folder.
     */
    private function insert(string $name, Kind $kind, string $source, ?int $size, ?string $mime, array $metadata, \Closure $fill): Added
    {
        $adding = BeforeEvent::ask(new Adding($this->path, $name, $kind, $source, $size, $mime));
        $folder = new self($adding->folder->writable());
        $folder->check(new Candidate($folder->path, $adding->name, $kind, $source, $size, $mime));
        $rules = $folder->rules();
        $others = $rules->single ? $folder->entries() : new Collection;
        $others->each(fn (Entry $other) => $other->assertDeletable());
        if ($adding->app !== null) {
            $metadata['app'] = $adding->app;
        }

        self::index($folder->path);
        $entry = new Entry;
        $entry->id = $entry->newUniqueId();
        $entry->folder = $folder->path->value();
        $entry->name = self::entryName($adding->name);
        $entry->kind = $kind;
        $entry->source = $source;
        $entry->position = self::nextPosition($folder->path);
        $entry->metadata = $metadata;
        $fill($entry);
        try {
            $entry->save();
        } catch (Throwable $error) {
            if ($entry->disk !== null && $entry->path !== null) {
                Storage::disk($entry->disk)->delete($entry->path);
            }
            throw $error;
        }

        $replaced = [];
        foreach ($others as $other) {
            $replaced[] = $other->id;
            $other->delete();
        }
        event(new AddedEvent($entry));

        return new Added($entry, $replaced);
    }

    /** The name of a new entry: the name, when it is valid, else a cleaned file name. */
    private static function entryName(string $name): string
    {
        try {
            return FolderPath::checkName($name);
        } catch (Exceptions\InvalidPath) {
            return Files::cleanName($name);
        }
    }

    /** Refuses a path inside a mount: mounts are read-only in this version. */
    private static function assertNotMount(FolderPath $path): void
    {
        if (Connection::forPath($path) !== null) {
            throw new Rejected('mounts are read-only');
        }
    }

    // Helpers for entries and folders.

    /** The position after the last entry in `folder`. */
    public static function nextPosition(FolderPath $folder): int
    {
        $max = Entry::query()->where('folder', $folder->value())->max('position');

        return $max === null ? 0 : ((int) $max) + 1;
    }

    /** Stores `path` and the folders above it that code does not declare, so that the browser lists them. */
    public static function index(FolderPath $path): void
    {
        $structure = app(Cabinet::class)->structure();
        $now = time();
        $rows = [];
        foreach ($path->ancestors() as $ancestor) {
            if ($structure->fixed($ancestor) === null) {
                $rows[] = [
                    'path' => $ancestor->value(),
                    'parent' => ($ancestor->parent() ?? FolderPath::root())->value(),
                    'name' => $ancestor->name(),
                    'created_at' => $now,
                    'updated_at' => $now,
                ];
            }
        }
        if ($rows !== []) {
            FolderRow::query()->insertOrIgnore($rows);
        }
    }

    /** Limits `query` to `column` at `path` or inside it. */
    public static function within($query, string $column, FolderPath $path)
    {
        return self::inside($query->where($column, $path->value()), $column, $path, 'or');
    }

    /**
     * Limits `query` to `column` strictly inside `path`. It compares a prefix, not `LIKE`, so
     * that the test is case-sensitive and has no wildcards.
     */
    public static function inside($query, string $column, FolderPath $path, string $boolean = 'and')
    {
        $prefix = $path->value().'/';
        $wrapped = $query->getQuery()->getGrammar()->wrap($column);

        return $query->whereRaw("substr({$wrapped}, 1, ?) = ?", [mb_strlen($prefix), $prefix], $boolean);
    }

    public function __toString(): string
    {
        return $this->path->value();
    }

    public function jsonSerialize(): string
    {
        return $this->path->value();
    }
}
