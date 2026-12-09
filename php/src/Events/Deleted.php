<?php

namespace Cabinet\Events;

/** After an entry and its files are deleted. The model is no longer in the database. */
final class Deleted
{
    public function __construct(public readonly \Cabinet\Models\Entry $entry) {}
}
