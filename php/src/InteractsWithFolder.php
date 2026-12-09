<?php

namespace Cabinet;

use InvalidArgumentException;

/**
 * The defaults of {@see HasFolder} for Eloquent models: the key is the model key, the label is
 * the key, and no models are listed in `BASE`.
 */
trait InteractsWithFolder
{
    public function folderKey(): string
    {
        return (string) $this->getKey();
    }

    public function folderLabel(): string
    {
        return $this->folderKey();
    }

    public static function findForFolder(string $key): ?static
    {
        return static::query()->whereKey($key)->first();
    }

    public static function listForFolder(): iterable
    {
        return [];
    }

    public function folder(): Folder
    {
        return Folder::at(FolderPath::parse((string) static::BASE)->child($this->folderKey()));
    }

    public function files(Folders|string $folder): Folder
    {
        if ($folder instanceof Folders && defined(static::class.'::FOLDERS') && ! $folder instanceof (static::FOLDERS)) {
            throw new InvalidArgumentException(sprintf('`%s` is not a folder of `%s`', $folder::class, static::class));
        }

        return $this->folder()->folder($folder instanceof Folders ? (string) $folder->value : $folder);
    }
}
