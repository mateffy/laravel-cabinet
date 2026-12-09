<?php

namespace Cabinet\Events;

use Cabinet\Models\Entry;

/** Before an entry goes into a role of a model, with `attach` or `sync`. Listeners can reject. */
final class Referencing extends BeforeEvent
{
    public function __construct(
        public readonly Entry $entry,
        public readonly string $model_type,
        public readonly string $model_key,
        public readonly string $role,
    ) {}
}
