<?php

namespace Cabinet\Events;

/** After a reference is made. */
final class Referenced
{
    public function __construct(public readonly \Cabinet\Models\Reference $reference) {}
}
