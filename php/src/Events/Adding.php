<?php

namespace Cabinet\Events;

use Cabinet\FolderPath;
use Cabinet\Kind;

/**
 * Before an upload, a link, a record or a remote entry is saved. Listeners can change the
 * name, the folder and `metadata.app`, or reject the entry.
 */
final class Adding extends BeforeEvent
{
    public function __construct(
        public FolderPath $folder,
        public string $name,
        public readonly Kind $kind,
        public readonly string $source,
        public readonly ?int $size = null,
        public readonly ?string $mime = null,
        public ?array $app = null,
    ) {}

    public function setName(string $name): void
    {
        $this->name = $name;
    }

    public function setFolder(FolderPath|string $folder): void
    {
        $this->folder = FolderPath::from($folder);
    }

    /** Sets `metadata.app`, which is free for the app. */
    public function setAppMetadata(?array $app): void
    {
        $this->app = $app;
    }
}
