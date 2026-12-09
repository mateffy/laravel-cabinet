<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Connection;

/** A connector with virtual folders, such as `@recent`. Name the `feeds` capability too. */
interface SupportsFeeds
{
    /**
     * The feed names without `@`, and their labels, such as `['recent' => 'Recent']`.
     *
     * @return array<string, string>
     */
    public function feeds(): array;

    /** One page of the feed `$name`, without its `@`. */
    public function feed(Connection $connection, string $name, ?string $cursor): RemotePage;
}
