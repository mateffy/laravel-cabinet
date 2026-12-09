<?php

namespace Cabinet\Events;

/** After a user folder is created. */
final class FolderCreated
{
    public function __construct(public readonly \Cabinet\FolderPath $path) {}
}
