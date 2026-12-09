<?php

namespace Cabinet;

use Cabinet\Support\Enums;
use Cabinet\Support\Fixed;
use Cabinet\Support\FixedFolder;
use Cabinet\Support\Mount;
use Illuminate\Support\Arr;

/**
 * The folders that code declares: structure folders, model folders and fixed folders. As the
 * Rust reference `Registry::fixed`, `declared_children` and `label` in `src/registry.rs`.
 */
final class Structure
{
    /** @param  list<Mount>  $mounts */
    public function __construct(private readonly array $mounts) {}

    /** What `path` is, when code declares it. */
    public function fixed(FolderPath $path): ?Fixed
    {
        if ($path->isRoot()) {
            return Fixed::structure();
        }
        foreach ($this->mounts as $mount) {
            if ($mount->base->isWithin($path)) {
                return Fixed::structure();
            }
            $rest = self::relative($path, $mount->base);
            if ($rest === null) {
                continue;
            }
            $segments = explode('/', $rest);
            if ($mount->model !== null && count($segments) === 1) {
                return Fixed::model($segments[0]);
            }
            $segment = match (true) {
                $mount->model !== null && count($segments) === 2 => $segments[1],
                $mount->model === null && count($segments) === 1 => $segments[0],
                default => null,
            };
            $folder = $segment === null ? null : $mount->folder($segment);
            if ($folder !== null) {
                return Fixed::folder($folder);
            }
        }

        return null;
    }

    /** The nearest fixed folder at or above `path`, and its path. */
    public function fixedFolderOf(FolderPath $path): ?array
    {
        foreach ($path->ancestors() as $candidate) {
            $fixed = $this->fixed($candidate);
            if ($fixed?->folder !== null) {
                return [$candidate, $fixed->folder];
            }
        }

        return null;
    }

    /** The rules of the nearest fixed folder at or above `path`, or rules that accept anything. */
    public function fixedRules(FolderPath $path): Rules
    {
        return $this->fixedFolderOf($path)[1]->rules ?? new Rules;
    }

    /**
     * The folders that code declares in `path`, with their labels.
     *
     * @return list<array{path: FolderPath, label: string, fixed: Fixed}>
     */
    public function declaredChildren(FolderPath $path): array
    {
        $children = [];
        $push = function (FolderPath $child, string $label, Fixed $fixed) use (&$children) {
            foreach ($children as $existing) {
                if ($existing['path']->equals($child)) {
                    return;
                }
            }
            $children[] = ['path' => $child, 'label' => $label, 'fixed' => $fixed];
        };
        foreach ($this->mounts as $mount) {
            if (! $mount->base->equals($path) && $mount->base->isWithin($path)) {
                $segment = explode('/', self::relative($mount->base, $path) ?? '')[0];
                $push($path->child($segment), Enums::titleCase($segment), Fixed::structure());

                continue;
            }
            if ($mount->model !== null && $mount->base->equals($path)) {
                foreach ($mount->model::listForFolder() as $model) {
                    $key = $model->folderKey();
                    $push($path->child($key), $model->folderLabel(), Fixed::model($key));
                }
            } elseif ($mount->model !== null && $path->parent()?->equals($mount->base)) {
                $this->pushFolders($push, $path, $mount->folders);
            } elseif ($mount->model === null && $mount->base->equals($path)) {
                $this->pushFolders($push, $path, $mount->folders);
            }
        }

        return $children;
    }

    /** The label of `path`: a model's label, a fixed folder's label, or its name. */
    public function label(FolderPath $path): string
    {
        $fixed = $this->fixed($path);
        if ($fixed === null) {
            return $path->name();
        }

        return match ($fixed->kind) {
            'fixed' => $fixed->folder->label,
            'model' => $this->modelLabel($path, (string) $fixed->key),
            default => $path->isRoot() ? 'Files' : Enums::titleCase($path->name()),
        };
    }

    private function modelLabel(FolderPath $path, string $key): string
    {
        // A `model` path is always one segment below its mount, so the mount is always found; the
        // key is the answer when the row is gone.
        $parent = $path->parent() ?? FolderPath::root();
        $mount = Arr::first($this->mounts, fn (Mount $mount) => $mount->model !== null && $mount->base->equals($parent));

        return $mount === null ? $key : ($mount->model::findForFolder($key)?->folderLabel() ?? $key);
    }

    /** @param  list<FixedFolder>  $folders */
    private function pushFolders(callable $push, FolderPath $path, array $folders): void
    {
        foreach ($folders as $folder) {
            $push($path->child($folder->segment), $folder->label, Fixed::folder($folder));
        }
    }

    /** `path` relative to `base`, when it lies strictly inside it. */
    private static function relative(FolderPath $path, FolderPath $base): ?string
    {
        if ($path->equals($base) || ! $path->isWithin($base)) {
            return null;
        }

        return $base->isRoot() ? $path->value() : substr($path->value(), strlen($base->value()) + 1);
    }
}
