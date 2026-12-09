<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Connection;

/** A connector that has a change feed. Name the `changes` capability too. */
interface SupportsChanges
{
    /** What changed since `$cursor`, and the cursor to store. A `null` cursor starts the feed. */
    public function changes(Connection $connection, ?string $cursor): RemoteChanges;
}
