<?php

namespace Cabinet\Events;

/** After an entry is renamed, moved or reordered. `changes` has the changed columns. */
final class Updated
{
    public function __construct(public readonly \Cabinet\Models\Entry $entry, public readonly array $changes = []) {}
}
