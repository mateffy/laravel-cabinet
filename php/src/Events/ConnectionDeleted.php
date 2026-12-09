<?php

namespace Cabinet\Events;

/** After a connection is deleted. */
final class ConnectionDeleted
{
    public function __construct(public readonly \Cabinet\Models\Connection $connection) {}
}
