<?php

namespace Cabinet\Events;

/** After a remote entry changes: `updated`, `missing`, `detached` or `deleted`. */
final class RemoteSynced
{
    public function __construct(public readonly \Cabinet\Models\Entry $entry, public readonly string $change) {}
}
