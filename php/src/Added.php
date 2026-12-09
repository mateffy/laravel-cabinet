<?php

namespace Cabinet;

use Cabinet\Models\Entry;

/** What `Folder::add()` made: the entry, and the entries that a `single` folder dropped for it. */
final class Added
{
    /** @param  list<string>  $replaced */
    public function __construct(
        public readonly Entry $entry,
        public readonly array $replaced = [],
    ) {}
}
