<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Connection;

/** A connector that can search its items. Name the `search` capability too. */
interface SupportsSearch
{
    /** One page of the items that match `$text`. */
    public function search(Connection $connection, string $text, ?string $cursor): RemotePage;
}
