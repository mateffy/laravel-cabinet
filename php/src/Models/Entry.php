<?php

namespace Cabinet\Models;

use BackedEnum;
use Cabinet\Cabinet;
use Cabinet\Candidate;
use Cabinet\Casts\AsKind;
use Cabinet\Casts\Json;
use Cabinet\Events\BeforeEvent;
use Cabinet\Events\Deleted;
use Cabinet\Events\Deleting;
use Cabinet\Events\Duplicated;
use Cabinet\Events\Unreferenced;
use Cabinet\Events\Updated;
use Cabinet\Events\Updating;
use Cabinet\Events\VariantMade;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\ExternalInfo;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Format;
use Cabinet\Kind;
use Cabinet\Preview;
use Cabinet\Role;
use Cabinet\Sources\Disk;
use Cabinet\Support\Json as JsonEncoder;
use Cabinet\Support\Storage;
use Cabinet\Transformers\Original;
use Illuminate\Contracts\Filesystem\Filesystem;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Concerns\HasUlids;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Throwable;

/**
 * One item in one folder: a stored file, a source item, a remote file, or a record. An entry
 * owns its bytes: deleting it deletes its original and its variants.
 *
 * @property string $id
 * @property string $folder
 * @property string $name
 * @property Kind $kind
 * @property string $source
 * @property int $position
 * @property string|null $disk
 * @property string|null $path
 * @property string|null $mime
 * @property int|null $size
 * @property string|null $checksum
 * @property array|null $variants
 * @property string|null $external_id
 * @property string|null $connection_id
 * @property string|null $version
 * @property string|null $sync_state
 * @property \Illuminate\Support\Carbon|null $synced_at
 * @property array|null $policy
 * @property string|null $record_type
 * @property string|null $record_key
 * @property array $metadata
 * @property \Illuminate\Support\Carbon $created_at
 * @property \Illuminate\Support\Carbon $updated_at
 */
class Entry extends Model
{
    use HasUlids;

    protected $table = 'cabinet_entries';

    protected $attributes = [
        'position' => 0,
        'metadata' => '{}',
    ];

    protected function casts(): array
    {
        return [
            'kind' => AsKind::class,
            'position' => 'integer',
            'size' => 'integer',
            'metadata' => Json::class.':object',
            'variants' => Json::class.':object',
            'policy' => Json::class.':object',
            'synced_at' => 'datetime',
        ];
    }

    // Queries and relations.

    /** The entry with this ID, or a 404 `no entry`. */
    public static function findOrFailById(string $id): self
    {
        return static::query()->find($id) ?? throw new EntryNotFound($id);
    }

    public function scopeInFolder(Builder $query, FolderPath|string $folder): void
    {
        $query->where('folder', (string) $folder);
    }

    public function scopeOrdered(Builder $query): void
    {
        $query->orderBy('position')->orderBy('name')->orderBy('id');
    }

    /**
     * Where the entry is used: the references of models to it.
     *
     * @return HasMany<Reference, $this>
     */
    public function references(): HasMany
    {
        return $this->hasMany(Reference::class);
    }

    /** @return BelongsTo<Connection, $this> */
    public function connection(): BelongsTo
    {
        return $this->belongsTo(Connection::class);
    }

    // What the entry is.

    public function folderPath(): FolderPath
    {
        return FolderPath::parse($this->folder);
    }

    /** Whether the entry has bytes on a disk. */
    public function hasBytes(): bool
    {
        return $this->disk !== null && $this->path !== null;
    }

    /** The size in bytes, for an entry with bytes. */
    public function bytesSize(): ?int
    {
        return $this->hasBytes() ? $this->size : null;
    }

    public function isRemote(): bool
    {
        return $this->connection_id !== null;
    }

    /** The message of the last failed copy of a remote entry, or `null`. */
    public function syncError(): ?string
    {
        $message = $this->metadata['error']['message'] ?? null;

        return is_string($message) ? $message : null;
    }

    /** Records a remote file that the remote system no longer has. The copy stays. */
    public function markMissing(): void
    {
        $this->sync_state = 'missing';
        $this->save();
    }

    /** Records a failed copy of a remote file, and counts the attempt. */
    public function markFailed(string $message): void
    {
        $attempts = (int) ($this->metadata['error']['attempts'] ?? 0) + 1;
        $this->metadata = [...$this->metadata ?? [], 'error' => ['message' => $message, 'attempts' => $attempts]];
        $this->sync_state = 'failed';
        $this->save();
    }

    /** What the source found, such as the title and the thumbnail of a video. */
    public function info(): ExternalInfo
    {
        return ExternalInfo::fromArray($this->metadata['info'] ?? null);
    }

    public function filesystem(): Filesystem
    {
        return Storage::disk((string) $this->disk);
    }

    /** The bytes of the original. */
    public function bytes(): string
    {
        return (string) $this->filesystem()->get((string) $this->path);
    }

    // URLs.

    /** The URL of the contents: the file, the page of the item, or the page of the record. */
    public function originalUrl(): ?string
    {
        return $this->hasBytes() ? $this->fileUrl('content') : $this->info()->url;
    }

    /** A URL that downloads the file, for entries with bytes. */
    public function downloadUrl(): ?string
    {
        return $this->hasBytes() ? $this->fileUrl('download') : null;
    }

    /**
     * The URL of `variant` of the image of the entry: its own for a file, of the thumbnail for
     * an item with one. `null` for entries without an image. As the Rust reference `variant_url`.
     */
    public function url(BackedEnum|string $variant): ?string
    {
        $cabinet = app(Cabinet::class);
        $name = $variant instanceof BackedEnum ? (string) $variant->value : $variant;
        $spec = $cabinet->spec($name);
        $transformer = $cabinet->transformerInstance();

        if ($this->hasBytes() && $this->kind === Kind::Image) {
            if ($transformer !== null && ! $transformer->makesFiles()) {
                $url = $transformer->url(new Original($this->urlForService(), Format::ofMime((string) $this->mime)), $spec);
                if ($url !== null) {
                    return $url;
                }
            }
            if ($transformer?->makesFiles() && config('cabinet.routes')) {
                return self::apiUrl("entries/{$this->id}/variants/{$name}");
            }
            $made = $this->variants[$name] ?? null;
            if (is_array($made) && isset($made['path'])) {
                return $this->temporaryUrl($made['path']);
            }

            return $this->fileUrl('content');
        }
        if (! $this->hasBytes()) {
            $thumbnail = $this->info()->thumbnail;
            if ($thumbnail === null) {
                return null;
            }
            if ($transformer !== null && ! $transformer->makesFiles()) {
                return $transformer->url(new Original($thumbnail), $spec) ?? $thumbnail;
            }

            return $thumbnail;
        }

        return null;
    }

    /** How the browser shows the entry. */
    public function preview(): Preview
    {
        if ($this->hasBytes()) {
            $url = $this->fileUrl('content');

            return match ($this->kind) {
                Kind::Image => str_starts_with((string) $this->mime, 'image/svg') ? Preview::none() : Preview::image($url),
                Kind::Video => Preview::video($url, (string) $this->mime),
                Kind::Audio => Preview::audio($url, (string) $this->mime),
                Kind::Pdf => Preview::pdf($url),
                default => Preview::none(),
            };
        }
        if ($this->record_type !== null) {
            $url = $this->info()->url;

            return $url === null ? Preview::none() : Preview::link($url);
        }
        $sources = app(Cabinet::class)->sources();
        $source = $sources[$this->source] ?? null;
        if ($source !== null) {
            return $source->preview((string) $this->external_id, $this->info());
        }
        // A remote entry without its copy yet: the connector thumbnail is the preview.
        $thumbnail = $this->info()->thumbnail;

        return $thumbnail === null ? Preview::none() : Preview::image($thumbnail);
    }

    /** The URL of a file of the API when it is on, else a temporary URL on the disk. */
    private function fileUrl(string $action): string
    {
        if (config('cabinet.routes')) {
            return self::apiUrl("entries/{$this->id}/{$action}");
        }

        return $this->temporaryUrl((string) $this->path);
    }

    private function temporaryUrl(string $path): string
    {
        $disk = $this->filesystem();
        try {
            return $disk->temporaryUrl($path, now()->addMinutes((int) config('cabinet.url_minutes', 60)));
        } catch (Throwable) {
            return $disk->url($path);
        }
    }

    /** A URL that an image service can fetch the original from. */
    private function urlForService(): string
    {
        $disk = $this->filesystem();
        try {
            return url($disk->url((string) $this->path));
        } catch (Throwable) {
            return url($disk->temporaryUrl((string) $this->path, now()->addMinutes((int) config('cabinet.url_minutes', 60))));
        }
    }

    public static function apiUrl(string $rest): string
    {
        return rtrim((string) config('cabinet.prefix', '/cabinet'), '/').'/'.$rest;
    }

    // JSON.

    /** The entry as the HTTP API gives it: `EntryData`. */
    public function data(): array
    {
        $cabinet = app(Cabinet::class);
        $variants = [];
        if ($this->kind === Kind::Image || $this->info()->thumbnail !== null) {
            foreach (array_keys($cabinet->variantSpecs()) as $name) {
                $url = $this->url((string) $name);
                if ($url !== null) {
                    $variants[(string) $name] = $url;
                }
            }
        }
        ksort($variants, SORT_STRING);

        return [
            'id' => $this->id,
            'folder' => $this->folder,
            'name' => $this->name,
            'kind' => $this->kind->value,
            'source' => $this->source,
            'size' => $this->size,
            'mime' => $this->mime,
            'url' => $this->originalUrl(),
            'download_url' => $this->downloadUrl(),
            'variants' => JsonEncoder::map($variants),
            'preview' => $this->preview()->toArray(),
            'info' => $this->info()->toArray(),
            'position' => $this->position,
            'created_at' => self::iso($this->created_at),
            'sync' => $this->connection_id === null ? null : [
                'state' => $this->sync_state,
                'connection' => $this->connection_id,
                'synced_at' => self::iso($this->synced_at),
                'version' => $this->version,
                'error' => $this->syncError(),
            ],
            'extra' => JsonEncoder::map($cabinet->extraOf($this)),
        ];
    }

    /** A time as ISO 8601 in UTC, such as `2026-12-10T09:00:00Z`. */
    public static function iso(?\DateTimeInterface $time): ?string
    {
        return $time === null ? null : gmdate('Y-m-d\TH:i:s\Z', $time->getTimestamp());
    }

    // Changes.

    /** Renames the entry. The name is one segment, without slashes. */
    public function rename(string $name): static
    {
        return $this->change(name: FolderPath::checkName($name));
    }

    /** Moves the entry to the end of `folder`, when the rules of that folder accept it. */
    public function moveTo(Folder|FolderPath|string $folder): static
    {
        return $this->change(folder: Folder::at($folder)->path());
    }

    /** Moves the entry to `position` in its folder, and shifts the others. */
    public function reposition(int $position): static
    {
        return $this->change(position: $position);
    }

    /**
     * Renames, moves or reorders the entry, after the listeners of `Updating`, which can change
     * the name and the folder.
     */
    public function change(?string $name = null, ?FolderPath $folder = null, ?int $position = null): static
    {
        $updating = BeforeEvent::ask(new Updating($this, $name ?? $this->name, $folder ?? $this->folderPath(), $position));
        $changed = false;
        if (! $updating->folder->equals($this->folder)) {
            $target = Folder::at($updating->folder->writable());
            $target->check(new Candidate($target->path(), $this->name, $this->kind, $this->source, $this->bytesSize(), $this->mime, $this));
            $this->position = Folder::nextPosition($target->path());
            Folder::index($target->path());
            $this->folder = $target->path()->value();
            $changed = true;
        }
        $newName = FolderPath::checkName($updating->name);
        if ($newName !== $this->name) {
            $this->name = $newName;
            $changed = true;
        }
        if ($changed) {
            $this->save();
        }
        if ($position !== null) {
            $this->moveInFolder($position);
        }
        event(new Updated($this));

        return $this;
    }

    private function moveInFolder(int $position): void
    {
        $others = static::query()->inFolder($this->folder)->ordered()->where('id', '!=', $this->id)->pluck('id')->all();
        $index = min(max($position, 0), count($others));
        array_splice($others, $index, 0, [$this->id]);
        $this->getConnection()->transaction(function () use ($others) {
            foreach ($others as $at => $id) {
                static::query()->whereKey($id)->toBase()->update(['position' => $at]);
            }
        });
        $this->position = $index;
        $this->syncOriginalAttribute('position');
    }

    /**
     * A new entry with a copy of the bytes and of the variants, in `folder`. A duplicate of a
     * remote entry is a local entry. A duplicate of a source item or a record copies the row.
     */
    public function duplicateTo(Folder|FolderPath|string $folder): self
    {
        $target = Folder::at($folder);
        $target->path()->writable();
        if ($this->isRemote() && ! $this->hasBytes()) {
            throw new Rejected('this remote file has no copy yet');
        }
        $source = $this->isRemote() ? Disk::NAME : $this->source;
        $target->check(new Candidate($target->path(), $this->name, $this->kind, $source, $this->bytesSize(), $this->mime, $this));
        $others = $target->rules()->single ? $target->entries() : null;
        $others?->each(fn (Entry $other) => $other->assertDeletable());

        Folder::index($target->path());
        $copy = $this->replicate(['created_at', 'updated_at']);
        $copy->id = $copy->newUniqueId();
        $copy->folder = $target->path()->value();
        $copy->source = $source;
        $copy->position = Folder::nextPosition($target->path());
        if ($this->isRemote()) {
            $copy->forceFill([
                'external_id' => null, 'connection_id' => null, 'version' => null,
                'sync_state' => null, 'synced_at' => null, 'policy' => null,
            ]);
        }
        $written = [];
        try {
            if ($this->hasBytes()) {
                $copy->disk = Storage::diskNameFor($target->path());
                $copy->path = Storage::pathFor($copy, basename((string) $this->path));
                $this->copyFile((string) $this->path, $copy->disk, $copy->path);
                $written[] = $copy->path;
                $variants = [];
                foreach ($this->variants ?? [] as $name => $made) {
                    if (! is_array($made) || ! isset($made['path'])) {
                        continue;
                    }
                    $path = Storage::pathFor($copy, basename((string) $made['path']));
                    $this->copyFile((string) $made['path'], $copy->disk, $path);
                    $written[] = $path;
                    $variants[$name] = [...$made, 'path' => $path];
                }
                $copy->variants = $variants === [] ? null : $variants;
            }
            $copy->save();
        } catch (Throwable $error) {
            foreach ($written as $path) {
                Storage::disk((string) $copy->disk)->delete($path);
            }
            throw $error;
        }
        foreach ($others ?? [] as $other) {
            $other->delete();
        }
        event(new Duplicated($this, $copy));

        return $copy;
    }

    private function copyFile(string $from, string $disk, string $to): void
    {
        if ($disk === $this->disk) {
            $this->filesystem()->copy($from, $to);

            return;
        }
        $stream = $this->filesystem()->readStream($from);
        try {
            Storage::disk($disk)->writeStream($to, $stream);
        } finally {
            if (is_resource($stream)) {
                fclose($stream);
            }
        }
    }

    /** Refuses when a model that exists uses the entry in a role with `OnDelete::Restrict`. */
    public function assertDeletable(): void
    {
        Role::checkRestrict([$this]);
    }

    /**
     * Deletes the entry, its references, its original and its variants. Refused when a
     * reference with `OnDelete::Restrict` uses it, or when a listener of `Deleting` rejects.
     */
    public function delete(): bool
    {
        if (! $this->exists) {
            return false;
        }
        $this->assertDeletable();
        BeforeEvent::ask(new Deleting($this));
        $references = $this->references()->get();
        $this->getConnection()->transaction(function () {
            $this->references()->delete();
            parent::delete();
        });
        foreach ($references as $reference) {
            event(new Unreferenced($reference));
        }
        $this->deleteFiles();
        event(new Deleted($this));

        return true;
    }

    private function deleteFiles(): void
    {
        if (! $this->hasBytes()) {
            return;
        }
        $disk = $this->filesystem();
        $disk->delete(array_values(array_filter([
            $this->path,
            ...array_map(fn ($made) => is_array($made) ? ($made['path'] ?? null) : null, $this->variants ?? []),
        ])));
        $directory = dirname((string) $this->path);
        if (str_ends_with($directory, $this->id) && $disk->files($directory) === [] && $disk->directories($directory) === []) {
            $disk->deleteDirectory($directory);
        }
    }

    /**
     * Asks the source again about a source item, or reads the title and the URL of a record
     * again. Returns whether the entry changed. A source that fails changes nothing.
     */
    public function refreshInfo(): bool
    {
        if ($this->hasBytes()) {
            return false;
        }
        if ($this->record_type !== null) {
            $class = \Illuminate\Database\Eloquent\Relations\Relation::getMorphedModel($this->record_type);
            $model = $class === null ? null : $class::query()->whereKey($this->record_key)->first();
            if (! $model instanceof \Cabinet\Placeable) {
                return false;
            }
            $info = ['title' => $model->recordTitle(), 'url' => $model->recordUrl()];
        } else {
            $source = app(Cabinet::class)->sources()[$this->source] ?? null;
            if ($source === null || $this->external_id === null) {
                return false;
            }
            try {
                $info = $source->resolve($this->external_id)->toArray();
            } catch (Throwable $error) {
                report($error);

                return false;
            }
        }
        $this->metadata = [...$this->metadata ?? [], 'info' => $info];
        $this->save();

        return true;
    }

    // Variants.

    /**
     * The stored variant `name`, made now with the transformer when it is not made yet. `null`
     * when the transformer cannot make it, such as for an SVG.
     *
     * @return array{path: string, mime: string, width: int, height: int, size: int}|null
     */
    public function makeVariant(BackedEnum|string $variant): ?array
    {
        $cabinet = app(Cabinet::class);
        $name = $variant instanceof BackedEnum ? (string) $variant->value : $variant;
        $spec = $cabinet->spec($name);
        $transformer = $cabinet->transformerInstance();
        if ($transformer === null || ! $transformer->makesFiles() || ! $this->hasBytes() || $this->kind !== Kind::Image) {
            return null;
        }
        $made = $this->variants[$name] ?? null;
        if (is_array($made) && isset($made['path']) && $this->filesystem()->exists($made['path'])) {
            return $made;
        }
        $bytes = $this->filesystem()->get((string) $this->path);
        $result = $bytes === null ? null : $transformer->make($bytes, $spec);
        if ($result === null) {
            return null;
        }
        $path = Storage::variantPath($this, $name, $result->format->extension());
        $this->filesystem()->put($path, $result->bytes);
        $made = [
            'path' => $path,
            'mime' => $result->format->mime(),
            'width' => $result->width,
            'height' => $result->height,
            'size' => strlen($result->bytes),
        ];
        $variants = $this->fresh()->variants ?? [];
        $variants[$name] = $made;
        ksort($variants, SORT_STRING);
        $this->variants = $variants;
        $this->save();
        event(new VariantMade($this->id, $name, $path));

        return $made;
    }

    /** Forgets the made variants, and deletes their files. */
    public function clearVariants(): void
    {
        $paths = array_values(array_filter(array_map(fn ($made) => is_array($made) ? ($made['path'] ?? null) : null, $this->variants ?? [])));
        if ($paths !== []) {
            $this->filesystem()->delete($paths);
        }
        $this->variants = null;
        $this->save();
    }
}
