<?php

namespace Cabinet;

/** An entry that is about to go into a folder: added, moved or duplicated. */
final class Candidate
{
    public function __construct(
        public readonly FolderPath $folder,
        public readonly string $name,
        public readonly Kind $kind,
        public readonly string $source,
        public readonly ?int $size = null,
        public readonly ?string $mime = null,
        /** The entry, when it exists already: for moves and duplicates. */
        public readonly ?Models\Entry $entry = null,
    ) {}
}
