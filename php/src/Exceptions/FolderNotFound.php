<?php

namespace Cabinet\Exceptions;

/** No folder at this path. 404. */
final class FolderNotFound extends CabinetException
{
    public function __construct(public readonly string $path)
    {
        parent::__construct("no folder `{$path}`", 404);
    }
}
