<?php

namespace Cabinet\Exceptions;

use RuntimeException;

/** What the app registered cannot work. The app does not start. */
final class Misconfigured extends RuntimeException
{
    /** @param  list<string>  $problems */
    public function __construct(public readonly array $problems)
    {
        parent::__construct("cabinet is misconfigured:\n- ".implode("\n- ", $problems));
    }
}
