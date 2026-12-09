<?php

namespace Cabinet\Exceptions;

/** No item with this ID in the remote system. 404. */
final class RemoteItemNotFound extends CabinetException
{
    public function __construct(public readonly string $id)
    {
        parent::__construct("no remote item `{$id}`", 404);
    }
}
