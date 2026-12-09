<?php

namespace Cabinet\Events;

/** After a connection is created. */
final class ConnectionCreated
{
    public function __construct(public readonly \Cabinet\Models\Connection $connection) {}
}
