<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;

/** A source with the defaults of the optional methods. */
abstract class BaseSource implements Source
{
    public function parse(string $url): ?string
    {
        return null;
    }

    public function isValidId(string $id): bool
    {
        return $id !== '' && strlen($id) <= 512;
    }

    public function resolve(string $id): ExternalInfo
    {
        return new ExternalInfo;
    }
}
