<?php

namespace Cabinet;

use Cabinet\Actions\ServerAction;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Models\Entry;
use Cabinet\Models\Folder as FolderRow;

/**
 * What a folder holds, as the browser shows it: the JSON `Listing`. As the Rust reference
 * `list` in `src/listing.rs`.
 */
final class Listing
{
    public static function of(FolderPath $path, ?string $search = null): array
    {
        $cabinet = app(Cabinet::class);
        $structure = $cabinet->structure();
        $fixed = $structure->fixed($path);
        $folder = Folder::at($path);
        $hasEntries = ! $path->isRoot() && Entry::query()->inFolder($path)->exists();
        if ($fixed === null && ! $folder->exists() && ! $hasEntries) {
            throw new FolderNotFound($path->value());
        }

        $folders = array_map(fn (array $child) => [
            'path' => $child['path']->value(),
            'name' => $child['path']->name(),
            'label' => $child['label'],
            'kind' => $child['fixed']->kind,
            'editable' => false,
        ], $structure->declaredChildren($path));

        $stored = FolderRow::query()->where('parent', $path->value())->get(['path', 'name'])
            ->sortBy(fn (FolderRow $row) => mb_strtolower($row->name), SORT_STRING)
            ->values();
        foreach ($stored as $row) {
            if (in_array($row->path, array_column($folders, 'path'), true)) {
                continue;
            }
            $child = FolderPath::parse($row->path);
            $childFixed = $structure->fixed($child);
            $kind = $childFixed->kind ?? 'dynamic';
            $folders[] = [
                'path' => $row->path,
                'name' => $row->name,
                'label' => $childFixed?->kind === 'model' ? $structure->label($child) : $row->name,
                'kind' => $kind,
                'editable' => $kind === 'dynamic',
            ];
        }

        $entries = Entry::query()->inFolder($path)->ordered()->get();
        $search = $search === null ? '' : mb_strtolower(FolderPath::trimUnicode($search));
        if ($search !== '') {
            $entries = $entries->filter(fn (Entry $entry) => str_contains(mb_strtolower($entry->name), $search))->values();
            $folders = array_values(array_filter($folders, fn (array $info) => str_contains(mb_strtolower($info['label']), $search)));
        }

        $breadcrumbs = [['path' => '', 'label' => $structure->label(FolderPath::root())]];
        foreach (array_reverse($path->ancestors()) as $ancestor) {
            $breadcrumbs[] = ['path' => $ancestor->value(), 'label' => $structure->label($ancestor)];
        }

        return [
            'folder' => [
                'path' => $path->value(),
                'name' => $path->name(),
                'label' => end($breadcrumbs)['label'],
                'kind' => $fixed->kind ?? 'dynamic',
                'editable' => $fixed === null,
            ],
            'breadcrumbs' => $breadcrumbs,
            'folders' => $folders,
            'entries' => $entries->map(fn (Entry $entry) => $entry->data())->all(),
            'rules' => $folder->rules()->toArray(),
            'remote' => [],
            'cursor' => null,
            'actions' => array_values(array_map(
                fn (ServerAction $action) => $action->info(),
                array_filter($cabinet->actions(), fn (ServerAction $action) => $action->showsIn($path)),
            )),
        ];
    }

    /** A folder as the HTTP API gives it: `FolderInfo`. */
    public static function info(FolderPath $path): array
    {
        $structure = app(Cabinet::class)->structure();
        $fixed = $structure->fixed($path);

        return [
            'path' => $path->value(),
            'name' => $path->name(),
            'label' => $structure->label($path),
            'kind' => $fixed->kind ?? 'dynamic',
            'editable' => $fixed === null,
        ];
    }
}
