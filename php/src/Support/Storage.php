<?php

namespace Cabinet\Support;

use Cabinet\Cabinet;
use Cabinet\FolderPath;
use Cabinet\Models\Entry;
use Illuminate\Contracts\Filesystem\Filesystem;
use Illuminate\Support\Facades\Storage as Disks;

/**
 * Where files go: `{tenant prefix}/{CABINET_DIRECTORY}/{entry id}/{file}` on the disk of the
 * nearest fixed folder, or on `CABINET_DISK`. An app can change the layout with
 * `Cabinet::layoutUsing()`.
 */
final class Storage
{
    public static function disk(string $name): Filesystem
    {
        return Disks::disk($name);
    }

    /** The name of the disk for new files in `folder`. */
    public static function diskNameFor(FolderPath $folder): string
    {
        $fixed = app(Cabinet::class)->structure()->fixedFolderOf($folder);

        return $fixed[1]->disk ?? (string) config('cabinet.disk', 'local');
    }

    /** The path on the disk of `file` of `entry`, such as `original.pdf` or `thumb.webp`. */
    public static function pathFor(Entry $entry, string $file): string
    {
        $cabinet = app(Cabinet::class);
        $layout = $cabinet->layout();
        if ($layout !== null) {
            return trim((string) $layout($entry, $file), '/');
        }
        $parts = array_filter([
            $cabinet->tenantPrefix(),
            trim((string) config('cabinet.directory', 'cabinet'), '/'),
            $entry->id,
            $file,
        ], fn (?string $part) => $part !== null && $part !== '');

        return implode('/', $parts);
    }

    /** The path of a variant next to the original: `{directory of the original}/{variant}.{ext}`. */
    public static function variantPath(Entry $entry, string $variant, string $extension): string
    {
        if (app(Cabinet::class)->layout() !== null) {
            return self::pathFor($entry, "{$variant}.{$extension}");
        }
        $directory = dirname((string) $entry->path);

        return ($directory === '.' ? '' : "{$directory}/")."{$variant}.{$extension}";
    }
}
