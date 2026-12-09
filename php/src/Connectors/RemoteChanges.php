<?php

namespace Cabinet\Connectors;

/** What changed in a remote system since a cursor: the changed items, the deleted IDs, and the new cursor. */
final class RemoteChanges
{
    /**
     * @param  list<RemoteItem>  $changed
     * @param  list<string>  $deleted
     */
    public function __construct(
        public readonly array $changed = [],
        public readonly array $deleted = [],
        public readonly ?string $cursor = null,
    ) {}
}
