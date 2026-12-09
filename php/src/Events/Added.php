<?php

namespace Cabinet\Events;

/** After an upload, a link, a record or a remote entry is saved. */
final class Added
{
    public function __construct(public readonly \Cabinet\Models\Entry $entry) {}
}
