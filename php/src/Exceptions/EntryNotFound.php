<?php

namespace Cabinet\Exceptions;

/** No entry with this ID. 404. */
final class EntryNotFound extends CabinetException
{
    public function __construct(public readonly string $id)
    {
        parent::__construct("no entry `{$id}`", 404);
    }
}
