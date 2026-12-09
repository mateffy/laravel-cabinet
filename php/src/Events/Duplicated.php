<?php

namespace Cabinet\Events;

/** After an entry is duplicated, with a copy of its bytes. */
final class Duplicated
{
    public function __construct(public readonly \Cabinet\Models\Entry $original, public readonly \Cabinet\Models\Entry $duplicate) {}
}
