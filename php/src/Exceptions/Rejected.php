<?php

namespace Cabinet\Exceptions;

/** The folder or role does not accept the entry, or a listener rejected the action. 422. */
final class Rejected extends CabinetException
{
    public function __construct(string $message)
    {
        parent::__construct($message, 422);
    }
}
