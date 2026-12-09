<?php

namespace Cabinet\Exceptions;

/** The authorizer refused. 403. */
final class Forbidden extends CabinetException
{
    public function __construct()
    {
        parent::__construct("this action is not allowed", 403);
    }
}
