<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Cabinet\Kind;
use Cabinet\Preview;

/** Files on a disk: uploads, and bytes from code. Always registered. */
final class Disk extends BaseSource
{
    public const NAME = 'disk';

    public function name(): string
    {
        return self::NAME;
    }

    public function kind(string $id): Kind
    {
        return Kind::Other;
    }

    public function isValidId(string $id): bool
    {
        return false;
    }

    public function preview(string $id, ExternalInfo $info): Preview
    {
        return Preview::none();
    }
}
