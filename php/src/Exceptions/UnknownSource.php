<?php

namespace Cabinet\Exceptions;

/** No source with this name is registered. 422. */
final class UnknownSource extends CabinetException
{
    public function __construct(public readonly string $name)
    {
        parent::__construct("no source `{$name}`", 422);
    }
}
