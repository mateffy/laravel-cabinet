<?php

namespace Cabinet\Events;

/** After an entry is renamed, moved or reordered. As the Rust reference `events::Updated`. */
final class Updated
{
    public function __construct(public readonly \Cabinet\Models\Entry $entry) {}
}
