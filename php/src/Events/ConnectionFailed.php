<?php

namespace Cabinet\Events;

/** After a connection fails, such as when its authentication fails. */
final class ConnectionFailed
{
    public function __construct(public readonly \Cabinet\Models\Connection $connection, public readonly string $error) {}
}
