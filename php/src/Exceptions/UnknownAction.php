<?php

namespace Cabinet\Exceptions;

/** No server action with this name. 404. */
final class UnknownAction extends CabinetException
{
    public function __construct(public readonly string $name)
    {
        parent::__construct("no action `{$name}`", 404);
    }
}
