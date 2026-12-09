<?php

namespace Cabinet\Exceptions;

/** No variant with this name. 404. */
final class UnknownVariant extends CabinetException
{
    public function __construct(public readonly string $name)
    {
        parent::__construct("no variant `{$name}`", 404);
    }
}
