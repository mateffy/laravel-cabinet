<?php

namespace Cabinet\Events;

/** After a user folder and everything in it is deleted. */
final class FolderDeleted
{
    public function __construct(public readonly \Cabinet\FolderPath $path) {}
}
