<?php

namespace Cabinet\Exceptions;

/** A folder with this path exists, or a folder would move into itself. 409. */
final class Conflict extends CabinetException
{
    public function __construct(string $message)
    {
        parent::__construct($message, 409);
    }
}
