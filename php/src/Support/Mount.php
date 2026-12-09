<?php

namespace Cabinet\Support;

use Cabinet\FolderPath;

/** Fixed folders at a base path: the folders of each model of a type, or of a part of the app. */
final class Mount
{
    /**
     * @param  list<FixedFolder>  $folders
     * @param  class-string|null  $model  For models: their folders are `base/{key}`, with the fixed folders inside.
     */
    public function __construct(
        public readonly FolderPath $base,
        public readonly array $folders,
        public readonly ?string $model = null,
    ) {}

    public function folder(string $segment): ?FixedFolder
    {
        foreach ($this->folders as $folder) {
            if ($folder->segment === $segment) {
                return $folder;
            }
        }

        return null;
    }
}
