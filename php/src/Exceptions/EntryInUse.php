<?php

namespace Cabinet\Exceptions;

/** The entry has a reference with `OnDelete::Restrict`. 409. */
final class EntryInUse extends CabinetException
{
    public function __construct(public readonly string $title, public readonly string $role)
    {
        parent::__construct("this entry is used by {$title} as {$role}", 409);
    }
}
