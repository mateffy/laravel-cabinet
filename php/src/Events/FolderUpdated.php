<?php

namespace Cabinet\Events;

use Cabinet\FolderPath;

/** After a user folder is renamed or moved, from `from` to `path`. */
final class FolderUpdated
{
    public function __construct(public readonly FolderPath $from, public readonly FolderPath $path) {}
}
