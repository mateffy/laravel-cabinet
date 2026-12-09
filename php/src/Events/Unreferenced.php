<?php

namespace Cabinet\Events;

/** After a reference is removed. The model is no longer in the database. */
final class Unreferenced
{
    public function __construct(public readonly \Cabinet\Models\Reference $reference) {}
}
