<?php

namespace Cabinet\Exceptions;

/** No registered source recognizes this URL. 422. */
final class UnknownUrl extends CabinetException
{
    public function __construct(public readonly string $url)
    {
        parent::__construct("no source recognizes `{$url}`", 422);
    }
}
