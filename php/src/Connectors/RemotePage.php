<?php

namespace Cabinet\Connectors;

/** One page of items of a remote folder or feed, and the cursor of the next page. */
final class RemotePage
{
    /** @param  list<RemoteItem>  $items */
    public function __construct(
        public readonly array $items = [],
        public readonly ?string $cursor = null,
    ) {}
}
