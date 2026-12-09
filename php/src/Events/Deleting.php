<?php

namespace Cabinet\Events;

use Cabinet\Models\Entry;

/** Before an entry is deleted. Listeners can reject. */
final class Deleting extends BeforeEvent
{
    public function __construct(public readonly Entry $entry) {}
}
