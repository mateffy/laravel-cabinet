<?php

namespace Cabinet\Exceptions;

/** The remote system refused or failed. 502, or 401 when the account is no longer authorized. */
final class RemoteFailed extends CabinetException
{
    public function __construct(string $message, public readonly bool $authentication = false, public readonly bool $missing = false)
    {
        parent::__construct($message, $authentication ? 401 : ($missing ? 404 : 502));
    }
}
