<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Cabinet\Kind;
use Cabinet\Preview;

/** Models of the app, placed in folders with `addRecord`. Always registered. */
final class Record extends BaseSource
{
    public const NAME = 'record';

    public function name(): string
    {
        return self::NAME;
    }

    public function kind(string $id): Kind
    {
        return Kind::Record;
    }

    public function isValidId(string $id): bool
    {
        return false;
    }

    public function preview(string $id, ExternalInfo $info): Preview
    {
        return $info->url === null ? Preview::none() : Preview::link($info->url);
    }
}
