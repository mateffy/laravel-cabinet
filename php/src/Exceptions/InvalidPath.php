<?php

namespace Cabinet\Exceptions;

/** A folder path or a name that is not allowed. 422. */
final class InvalidPath extends CabinetException
{
    public function __construct(public readonly string $path, public readonly string $reason)
    {
        parent::__construct("the path `{$path}` is not valid: {$reason}", 422);
    }
}
