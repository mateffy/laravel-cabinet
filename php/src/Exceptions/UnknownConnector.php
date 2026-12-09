<?php

namespace Cabinet\Exceptions;

/** No connector with this name is registered. 422. */
final class UnknownConnector extends CabinetException
{
    public function __construct(public readonly string $name)
    {
        parent::__construct("no connector `{$name}`", 422);
    }
}
