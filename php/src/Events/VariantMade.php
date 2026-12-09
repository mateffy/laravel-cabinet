<?php

namespace Cabinet\Events;

use Cabinet\Models\Entry;

/** After a variant is made and stored at `path` on the disk of the entry. */
final class VariantMade
{
    public function __construct(
        public readonly Entry $entry,
        public readonly string $variant,
        public readonly string $path,
    ) {}
}
