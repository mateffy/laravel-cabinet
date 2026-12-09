<?php

namespace Cabinet\Events;

use Cabinet\FolderPath;
use Cabinet\Models\Entry;

/** Before an entry is renamed, moved or reordered. Listeners can change the name and the folder, or reject. */
final class Updating extends BeforeEvent
{
    public function __construct(
        public readonly Entry $entry,
        public string $name,
        public FolderPath $folder,
        public readonly ?int $position = null,
    ) {}

    public function setName(string $name): void
    {
        $this->name = $name;
    }

    public function setFolder(FolderPath|string $folder): void
    {
        $this->folder = FolderPath::from($folder);
    }
}
