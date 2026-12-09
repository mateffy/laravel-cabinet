<?php

namespace Cabinet\Console;

use Cabinet\Cabinet;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\FolderPath;
use Cabinet\Models\Entry;
use Cabinet\Models\Folder as FolderRow;
use Cabinet\Models\Reference;
use Cabinet\Support\Files;
use Cabinet\Support\Storage;
use Illuminate\Console\Command;
use Illuminate\Database\Connection;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Database\Schema\Builder;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use Throwable;

/**
 * Moves the data of PHP cabinet 1 into the tables of cabinet 2 (specification section 18).
 *
 * The bytes stay where they are: `disk` and `path` point to the files that cabinet 1 wrote. With
 * `--move` the files go to the layout of section 6 and the variants are made. The command can run
 * more than once: it finds the entries that it made before by their `external_id`
 * (`media:{id}` or `basic:{id}`), and it ignores references that exist already.
 */
final class Upgrade extends Command
{
    protected $signature = 'cabinet:upgrade
        {--dry-run : Report what the command would do, and write nothing}
        {--move : Move the files into the version 2 layout and make the variants}
        {--drop-old : Drop the old tables after a successful run}';

    protected $description = 'Move the data of cabinet 1 into the tables of cabinet 2';

    public function handle(Cabinet $cabinet): int
    {
        $name = config('cabinet.connection') ?: null;
        $connection = DB::connection($name);
        $schema = Schema::connection($name);
        $tables = [
            'directories' => self::oldTable($schema, 'directories'),
            'basic_files' => self::oldTable($schema, 'basic_files'),
            'file_refs' => self::oldTable($schema, 'file_refs'),
        ];
        if (array_filter($tables) === []) {
            $this->components->info('There is no cabinet 1 data to move.');

            return self::SUCCESS;
        }

        try {
            $plan = $this->plan($connection, $schema, $tables);
        } catch (Misconfigured $error) {
            $this->components->error($error->getMessage());

            return self::FAILURE;
        }

        $this->report($plan);
        if (! $this->option('dry-run')) {
            $this->apply($plan, $cabinet, (bool) $this->option('move'));
        }
        $this->dropOld($schema, $tables, $plan);

        return self::SUCCESS;
    }

    /**
     * The old tables of cabinet 1. The colon is the name that cabinet 1 used; the underscore is
     * the name in the specification, and some installs renamed them.
     */
    private static function oldTable(Builder $schema, string $name): ?string
    {
        foreach (["cabinet:{$name}", "cabinet_{$name}"] as $table) {
            if ($schema->hasTable($table)) {
                return $table;
            }
        }

        return null;
    }

    /**
     * Reads the old tables and works out what the command writes. It writes nothing itself, so
     * `--dry-run` can report the same plan.
     *
     * @param  array{directories: ?string, basic_files: ?string, file_refs: ?string}  $tables
     * @return array{
     *     folders: list<array<string, mixed>>,
     *     candidates: list<array{path: string, translation_key: string}>,
     *     entries: list<array<string, mixed>>,
     *     references: list<array<string, mixed>>,
     *     skipped: list<string>,
     *     new_folders: int,
     *     new_entries: int,
     *     new_references: int,
     * }
     */
    private function plan(Connection $connection, Builder $schema, array $tables): array
    {
        $directories = self::rows($connection, $tables['directories']);
        $basicFiles = self::rows($connection, $tables['basic_files']);
        $media = $schema->hasTable('media') ? self::rows($connection, 'media') : [];
        $fileRefs = self::rows($connection, $tables['file_refs']);

        [$paths, $candidates, $blocked, $skipped] = $this->folderPaths($directories);
        $folders = $this->folderRows($directories, $paths, $blocked, $skipped);

        [$entries, $byLegacy, $byDiskPath, $entrySkipped] = $this->entryRows($directories, $basicFiles, $media, $paths, $blocked);
        array_push($skipped, ...$entrySkipped);

        [$references, $referenceSkipped] = $this->referenceRows($fileRefs, $entries, $byLegacy, $byDiskPath);
        array_push($skipped, ...$referenceSkipped);

        return [
            'folders' => $folders,
            'candidates' => $candidates,
            'entries' => $entries,
            'references' => $references,
            'skipped' => $skipped,
            'new_folders' => $this->newFolders($folders),
            'new_entries' => count(array_filter($entries, fn (array $entry) => $entry['existing'] === null)),
            'new_references' => $this->newReferences($references),
        ];
    }

    /** @return list<array<string, mixed>> */
    private static function rows(Connection $connection, ?string $table): array
    {
        if ($table === null) {
            return [];
        }

        return $connection->table($table)->get()->map(fn (object $row) => (array) $row)->all();
    }

    /**
     * The path of every old directory. A protected directory with a translation key is a
     * candidate for a fixed folder: the command does not guess the base, and skips it and
     * everything inside it.
     *
     * @param  list<array<string, mixed>>  $directories
     * @return array{
     *     0: array<string, FolderPath>,
     *     1: list<array{path: string, translation_key: string}>,
     *     2: array<string, string>,
     *     3: list<string>,
     * }
     */
    private function folderPaths(array $directories): array
    {
        $byId = [];
        foreach ($directories as $directory) {
            $byId[(string) $directory['id']] = $directory;
        }

        $paths = [];
        $problems = [];
        $visiting = [];
        $resolve = function (string $id) use (&$resolve, &$paths, &$problems, &$visiting, $byId): FolderPath {
            if (isset($paths[$id])) {
                return $paths[$id];
            }
            if (isset($visiting[$id])) {
                $problems[] = "the directory `{$id}` is its own parent; it goes to the root";

                return FolderPath::root();
            }
            $visiting[$id] = true;
            $directory = $byId[$id];
            $parent = trim((string) ($directory['parent_directory_id'] ?? ''));
            $base = $parent === '' || ! isset($byId[$parent]) ? FolderPath::root() : $resolve($parent);
            unset($visiting[$id]);

            return $paths[$id] = $base->child((string) ($directory['name'] ?? ''));
        };

        foreach (array_keys($byId) as $id) {
            $resolve($id);
        }

        $candidates = [];
        foreach ($directories as $directory) {
            $key = trim((string) ($directory['translation_key'] ?? ''));
            if (! (bool) ($directory['is_protected'] ?? false) || $key === '') {
                continue;
            }
            $candidates[(string) $directory['id']] = [
                'path' => (string) $paths[(string) $directory['id']],
                'translation_key' => $key,
            ];
        }

        $candidateAt = [];
        foreach ($candidates as $candidate) {
            $candidateAt[$candidate['path']] = $candidate['translation_key'];
        }
        $blocked = [];
        foreach ($paths as $id => $path) {
            foreach ($path->ancestors() as $ancestor) {
                if (isset($candidateAt[$ancestor->value()])) {
                    $blocked[$id] = $ancestor->value();
                    break;
                }
            }
        }

        return [$paths, array_values($candidates), $blocked, $problems];
    }

    /**
     * @param  list<array<string, mixed>>  $directories
     * @param  array<string, FolderPath>  $paths
     * @param  array<string, string>  $blocked
     * @param  list<string>  $skipped
     * @return list<array<string, mixed>>
     */
    private function folderRows(array $directories, array $paths, array $blocked, array &$skipped): array
    {
        $rows = [];
        $seen = [];
        foreach ($directories as $directory) {
            $id = (string) $directory['id'];
            if (isset($blocked[$id])) {
                continue;
            }
            $path = $paths[$id];
            if ($path->isRoot()) {
                continue;
            }
            $problem = $this->pathProblem($path);
            if ($problem !== null) {
                $skipped[] = "the directory `{$directory['name']}` is skipped: {$problem}";

                continue;
            }
            if (isset($seen[$path->value()])) {
                $skipped[] = "the directory `{$directory['name']}` has the same path as another directory; its entries go to that folder";

                continue;
            }
            $seen[$path->value()] = true;
            $rows[] = [
                'path' => $path->value(),
                'parent' => ($path->parent() ?? FolderPath::root())->value(),
                'name' => $path->name(),
                'rules' => null,
                'created_at' => self::timestamp($directory['created_at'] ?? null),
                'updated_at' => self::timestamp($directory['updated_at'] ?? null),
            ];
        }

        return $rows;
    }

    /**
     * The entries of the media library items and the basic files. The bytes stay where they are;
     * `--move` changes where they are in `apply()`.
     *
     * @param  list<array<string, mixed>>  $directories
     * @param  list<array<string, mixed>>  $basicFiles
     * @param  list<array<string, mixed>>  $media
     * @param  array<string, FolderPath>  $paths
     * @param  array<string, string>  $blocked
     * @return array{
     *     0: list<array<string, mixed>>,
     *     1: array<string, int>,
     *     2: array<string, list<int>>,
     *     3: list<string>,
     * }
     */
    private function entryRows(array $directories, array $basicFiles, array $media, array $paths, array $blocked): array
    {
        $directoryById = [];
        foreach ($directories as $directory) {
            $directoryById[(string) $directory['id']] = $directory;
        }

        $skipped = [];
        $items = [];
        foreach ($basicFiles as $file) {
            $items[] = [
                'legacy' => 'basic:'.(string) $file['id'],
                'name' => (string) ($file['name'] ?? ''),
                'mime' => (string) ($file['mime_type'] ?? ''),
                'disk' => (string) ($file['disk'] ?? ''),
                'path' => (string) ($file['path'] ?? ''),
                'size' => null,
                'position' => 0,
                'directory' => (string) ($file['directory_id'] ?? ''),
                'created_at' => self::timestamp($file['created_at'] ?? null),
                'updated_at' => self::timestamp($file['updated_at'] ?? null),
            ];
        }
        foreach ($media as $item) {
            // A conversion of the Media Library is a media row too. Only a row of a cabinet
            // directory is a file of cabinet.
            $directory = (string) ($item['model_id'] ?? '');
            if (! isset($directoryById[$directory])) {
                continue;
            }
            $items[] = [
                'legacy' => 'media:'.(string) $item['id'],
                'name' => (string) ($item['name'] ?? $item['file_name'] ?? ''),
                'mime' => (string) ($item['mime_type'] ?? ''),
                'disk' => (string) ($item['disk'] ?? ''),
                'path' => trim((string) ($item['id'] ?? '').'/'.(string) ($item['file_name'] ?? ''), '/'),
                'size' => is_numeric($item['size'] ?? null) ? (int) $item['size'] : null,
                'position' => (int) ($item['order_column'] ?? 0),
                'directory' => $directory,
                'created_at' => self::timestamp($item['created_at'] ?? null),
                'updated_at' => self::timestamp($item['updated_at'] ?? null),
            ];
        }

        $existing = [];
        foreach (array_chunk(array_map(fn (array $item) => $item['legacy'], $items), 500) as $keys) {
            foreach (Entry::query()->where('source', 'disk')->whereIn('external_id', $keys)->get() as $entry) {
                $existing[(string) $entry->external_id] = $entry;
            }
        }

        $entries = [];
        $byLegacy = [];
        $byDiskPath = [];
        foreach ($items as $item) {
            $folder = $item['directory'] === '' ? FolderPath::root() : ($paths[$item['directory']] ?? null);
            if ($folder === null) {
                $skipped[] = "`{$item['name']}` points to a directory that does not exist; it is skipped";

                continue;
            }
            if (isset($blocked[$item['directory']])) {
                $skipped[] = "`{$item['name']}` is inside `{$blocked[$item['directory']]}`, which is a candidate for a fixed folder; it is skipped";

                continue;
            }
            $problem = $this->pathProblem($folder);
            if ($problem !== null) {
                $skipped[] = "`{$item['name']}` is skipped: {$problem}";

                continue;
            }
            $name = Files::cleanName($item['name']);
            $mime = $item['mime'] !== '' ? $item['mime'] : Files::mimeOf('', $name);
            $disk = $item['disk'] !== '' ? $item['disk'] : (string) config('cabinet.disk', 'local');
            $entry = $existing[$item['legacy']] ?? null;
            $id = $entry instanceof Entry ? $entry->id : (new Entry)->newUniqueId();
            $kind = app(Cabinet::class)->kindOf($mime, $name);
            $index = count($entries);
            $entries[] = [
                'legacy' => $item['legacy'],
                'existing' => $entry,
                'id' => $id,
                'row' => [
                    'id' => $id,
                    'folder' => $folder->value(),
                    'name' => $name,
                    'kind' => $kind->value,
                    'source' => 'disk',
                    'position' => $item['position'],
                    'disk' => $disk,
                    'path' => $item['path'],
                    'mime' => $mime,
                    'size' => $item['size'] ?? $this->sizeOf($disk, $item['path'], $skipped),
                    'checksum' => null,
                    'variants' => null,
                    'external_id' => $item['legacy'],
                    'metadata' => '{}',
                    'created_at' => $item['created_at'],
                    'updated_at' => $item['updated_at'],
                ],
            ];
            $byLegacy[$item['legacy']] = $index;
            if ($item['path'] !== '') {
                $byDiskPath[$disk.'|'.$item['path']][] = $index;
            }
        }

        return [$entries, $byLegacy, $byDiskPath, $skipped];
    }

    /**
     * @param  list<array<string, mixed>>  $fileRefs
     * @param  list<array<string, mixed>>  $entries
     * @param  array<string, int>  $byLegacy
     * @param  array<string, list<int>>  $byDiskPath
     * @return array{0: list<array<string, mixed>>, 1: list<string>}
     */
    private function referenceRows(array $fileRefs, array $entries, array $byLegacy, array $byDiskPath): array
    {
        $types = [];
        foreach ($fileRefs as $reference) {
            $type = trim((string) ($reference['attached_to_type'] ?? ''));
            if ($type !== '') {
                $types[$type] = true;
            }
        }
        $problems = [];
        $morphs = [];
        foreach (array_keys($types) as $type) {
            $morph = self::morphType($type);
            if ($morph === null) {
                $problems[] = "the model `{$type}` has references or records, but no morph alias; add it to `Relation::enforceMorphMap([...])`";

                continue;
            }
            $morphs[$type] = $morph;
        }
        if ($problems !== []) {
            throw new Misconfigured($problems);
        }

        $skipped = [];
        $references = [];
        $seen = [];
        foreach ($fileRefs as $reference) {
            $modelType = trim((string) ($reference['attached_to_type'] ?? ''));
            $modelKey = trim((string) ($reference['attached_to_id'] ?? ''));
            if ($modelType === '' || $modelKey === '') {
                $skipped[] = 'a reference without a model stays in the old table';

                continue;
            }
            $index = $this->entryOf($reference, $byLegacy, $byDiskPath);
            if ($index === null) {
                $name = (string) ($reference['path'] ?? $reference['model_id'] ?? $reference['id'] ?? '');
                $skipped[] = "the reference to `{$name}` has no entry; it is skipped";

                continue;
            }
            $role = trim((string) ($reference['attached_as'] ?? ''));
            if ($role === '') {
                // Cabinet 1 allowed no role. `default` is the role of those references in the
                // Rector set too.
                $role = 'default';
            }
            if (strlen($role) > 64) {
                $skipped[] = "the reference `{$reference['id']}` has a role longer than 64 bytes; it is skipped";

                continue;
            }
            if (strlen($modelKey) > 191) {
                $skipped[] = "the reference `{$reference['id']}` has a model key longer than 191 bytes; it is skipped";

                continue;
            }
            $row = [
                'id' => (new Reference)->newUniqueId(),
                'entry_id' => (string) $entries[$index]['id'],
                'model_type' => $morphs[$modelType],
                'model_key' => $modelKey,
                'role' => $role,
                'position' => (int) ($reference['attached_order'] ?? 0),
                'created_at' => self::timestamp($reference['created_at'] ?? null),
                'updated_at' => self::timestamp($reference['updated_at'] ?? null),
            ];
            $key = "{$row['model_type']}|{$row['model_key']}|{$row['role']}|{$row['entry_id']}";
            if (isset($seen[$key])) {
                continue;
            }
            $seen[$key] = true;
            $references[] = $row;
        }

        return [$references, $skipped];
    }

    /**
     * The entry that an old reference points to: the basic file or media item of its source, else
     * the file at its `disk` and `path` when exactly one entry has those.
     *
     * @param  array<string, mixed>  $reference
     * @param  array<string, int>  $byLegacy
     * @param  array<string, list<int>>  $byDiskPath
     */
    private function entryOf(array $reference, array $byLegacy, array $byDiskPath): ?int
    {
        $source = (string) ($reference['source'] ?? '');
        $modelId = trim((string) ($reference['model_id'] ?? ''));
        if ($modelId !== '') {
            $legacy = match ($source) {
                'basic' => 'basic:'.$modelId,
                'spatie-media', 'media' => 'media:'.$modelId,
                default => null,
            };
            if ($legacy !== null && isset($byLegacy[$legacy])) {
                return $byLegacy[$legacy];
            }
        }
        $disk = (string) ($reference['disk'] ?? '');
        $path = (string) ($reference['path'] ?? '');
        $matches = $disk !== '' && $path !== '' ? ($byDiskPath[$disk.'|'.$path] ?? []) : [];

        return count($matches) === 1 ? $matches[0] : null;
    }

    private function sizeOf(string $disk, string $path, array &$skipped): ?int
    {
        if ($path === '') {
            return null;
        }
        try {
            return Storage::disk($disk)->size($path);
        } catch (Throwable) {
            $skipped[] = "the size of `{$path}` on the disk `{$disk}` is unknown; it is left empty";

            return null;
        }
    }

    /** The morph type of an old `attached_to_type`, or `null` when the model has no alias. */
    private static function morphType(string $type): ?string
    {
        if (Relation::getMorphedModel($type) !== null) {
            return $type;
        }
        if (class_exists($type) && is_subclass_of($type, Model::class)) {
            $alias = Relation::getMorphAlias($type);

            return $alias === $type ? null : $alias;
        }

        return null;
    }

    private function pathProblem(FolderPath $path): ?string
    {
        return match (true) {
            $path->isReserved() => 'a segment starts with `@`, which is reserved',
            strlen($path->value()) > FolderPath::MAX_PATH => 'the path is longer than 512 bytes',
            default => null,
        };
    }

    private static function timestamp(mixed $value): int
    {
        if (is_numeric($value)) {
            return (int) $value;
        }
        $time = is_string($value) && $value !== '' ? strtotime($value) : false;

        return $time === false ? time() : $time;
    }

    /** @param list<array<string, mixed>> $folders */
    private function newFolders(array $folders): int
    {
        $paths = array_map(fn (array $folder) => (string) $folder['path'], $folders);
        $existing = [];

        foreach (array_chunk($paths, 500) as $chunk) {
            foreach (FolderRow::query()->whereIn('path', $chunk)->pluck('path')->all() as $path) {
                $existing[(string) $path] = true;
            }
        }

        return count(array_filter($paths, fn (string $path) => ! isset($existing[$path])));
    }

    /**
     * The references that are not in the table yet, for the report and for `--dry-run`.
     *
     * @param  list<array<string, mixed>>  $references
     */
    private function newReferences(array $references): int
    {
        $types = array_values(array_unique(array_map(fn (array $reference) => (string) $reference['model_type'], $references)));
        $existing = [];
        foreach (array_chunk($types, 500) as $chunk) {
            $rows = Reference::query()->select(['model_type', 'model_key', 'role', 'entry_id'])
                ->whereIn('model_type', $chunk)->toBase()->get();
            foreach ($rows as $row) {
                $existing["{$row->model_type}|{$row->model_key}|{$row->role}|{$row->entry_id}"] = true;
            }
        }

        return count(array_filter($references, function (array $reference) use ($existing) {
            $key = "{$reference['model_type']}|{$reference['model_key']}|{$reference['role']}|{$reference['entry_id']}";

            return ! isset($existing[$key]);
        }));
    }

    /** @param array<string, mixed> $plan */
    private function report(array $plan): void
    {
        $verb = $this->option('dry-run') ? 'would be' : 'were';
        $this->components->success(sprintf(
            '%d folders, %d entries and %d references %s moved.',
            $plan['new_folders'],
            $plan['new_entries'],
            $plan['new_references'],
            $verb,
        ));
        foreach ($plan['candidates'] as $candidate) {
            $this->components->warn("`{$candidate['path']}` is protected and has the translation key `{$candidate['translation_key']}`; declare it as a fixed folder in a `Folders` enum, then run this command again");
        }
        foreach ($plan['skipped'] as $message) {
            $this->components->warn($message);
        }
    }

    /**
     * Writes the plan: folders, entries, references, and with `--move` the files and the variants.
     *
     * @param  array<string, mixed>  $plan
     */
    private function apply(array $plan, Cabinet $cabinet, bool $move): void
    {
        foreach (array_chunk($plan['folders'], 100) as $chunk) {
            FolderRow::query()->insertOrIgnore($chunk);
        }
        foreach (array_chunk($plan['entries'], 100) as $chunk) {
            $rows = array_values(array_map(fn (array $entry) => $entry['row'], array_filter($chunk, fn (array $entry) => $entry['existing'] === null)));
            if ($rows !== []) {
                Entry::query()->insert($rows);
            }
        }
        foreach (array_chunk($plan['references'], 100) as $chunk) {
            Reference::query()->insertOrIgnore($chunk);
        }
        if (! $move) {
            return;
        }
        $moved = 0;
        foreach ($plan['entries'] as $item) {
            $entry = Entry::query()->find($item['id']);
            if ($entry === null) {
                continue;
            }
            $problem = $this->moveBytes($entry);
            if ($problem !== null) {
                $this->components->warn($problem);

                continue;
            }
            if ($entry->wasChanged()) {
                $moved++;
            }
            // Also on a later run: a run that stopped before the variants leaves them missing.
            foreach (array_keys($cabinet->variantSpecs()) as $variant) {
                try {
                    $entry->makeVariant((string) $variant);
                } catch (Throwable $error) {
                    $this->components->warn("the variant `{$variant}` of `{$entry->name}` could not be made: {$error->getMessage()}");
                }
            }
        }
        $this->components->success("{$moved} files are in the version 2 layout.");
    }

    /**
     * Moves the bytes of an entry to the layout of specification section 6 and stores the new
     * disk and path. Returns why it did not move, or `null` when it did or had nothing to do.
     */
    private function moveBytes(Entry $entry): ?string
    {
        $model = new Entry;
        $model->id = $entry->id;
        $model->folder = $entry->folder;
        $model->name = $entry->name;
        $model->kind = $entry->kind;
        $disk = Storage::diskNameFor($model->folderPath());
        $path = Storage::pathFor($model, 'original.'.Files::storedExtension($entry->name, (string) $entry->mime));
        if ($entry->disk === $disk && $entry->path === $path) {
            return null;
        }

        $fromDisk = (string) $entry->disk;
        $fromPath = (string) $entry->path;
        try {
            if ($fromPath === '' || ! Storage::disk($fromDisk)->exists($fromPath)) {
                return "`{$entry->name}` is not on the disk `{$fromDisk}` at `{$fromPath}`; it stays where it is";
            }
            $this->copyFile($fromDisk, $fromPath, $disk, $path);
            Storage::disk($fromDisk)->delete($fromPath);
            $entry->disk = $disk;
            $entry->path = $path;
            if ($entry->size === null) {
                $entry->size = Storage::disk($disk)->size($path);
            }
            $entry->save();
        } catch (Throwable $error) {
            return "`{$entry->name}` could not move: {$error->getMessage()}";
        }

        return null;
    }

    private function copyFile(string $fromDisk, string $fromPath, string $disk, string $path): void
    {
        if ($fromDisk === $disk) {
            Storage::disk($disk)->move($fromPath, $path);

            return;
        }
        $stream = Storage::disk($fromDisk)->readStream($fromPath);
        try {
            Storage::disk($disk)->writeStream($path, $stream);
        } finally {
            if (is_resource($stream)) {
                fclose($stream);
            }
        }
    }

    /**
     * @param  array{directories: ?string, basic_files: ?string, file_refs: ?string}  $tables
     * @param  array<string, mixed>  $plan
     */
    private function dropOld(Builder $schema, array $tables, array $plan): void
    {
        if (! $this->option('drop-old')) {
            return;
        }
        if ($this->option('dry-run')) {
            $this->components->info('The old tables would be dropped.');

            return;
        }
        if ($plan['skipped'] !== [] || $plan['candidates'] !== []) {
            $this->components->warn('The old tables stay: some records were skipped or wait for a fixed folder. Fix them, run the command again, and then drop them.');

            return;
        }
        foreach (['file_refs', 'basic_files', 'directories'] as $name) {
            if ($tables[$name] !== null) {
                $schema->dropIfExists($tables[$name]);
            }
        }
        $this->components->success('The old tables are dropped.');
    }
}
