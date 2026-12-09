<?php

namespace Cabinet\Exceptions;

/** Fixed folders and model folders come from code: users cannot rename, move or delete them. 403. */
final class FixedFolder extends CabinetException
{
    public function __construct(public readonly string $path)
    {
        parent::__construct("the folder `{$path}` is fixed in code", 403);
    }
}
