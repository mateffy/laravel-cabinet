<?php

namespace Cabinet\Exceptions;

/** No connection with this ID. 404. */
final class ConnectionNotFound extends CabinetException
{
    public function __construct(public readonly string $id)
    {
        parent::__construct("no connection `{$id}`", 404);
    }
}
