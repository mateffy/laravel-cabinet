<?php

namespace Cabinet;

use Cabinet\Models\Connection;
use Cabinet\Models\Entry;

/** What an action is done to: a folder, and the entry, the connection or the server action when there is one. */
final class Target
{
    public function __construct(
        /** The folder: the one that is listed or added to, or the one that holds the entry. */
        public readonly FolderPath $folder,
        public readonly ?Entry $entry = null,
        public readonly ?Connection $connection = null,
        /** The name of the server action, for `Action::Run`. */
        public readonly ?string $action = null,
    ) {}
}
