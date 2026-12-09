<?php

namespace App\Models;

use Cabinet\Facades\Cabinet;

final class Post
{
    public function attachWithoutTo($file): void
    {
        Cabinet::attach($file);
    }

    public function syncMissing($file): void
    {
        Cabinet::syncOne($this, 'thumbnail');
    }

    public function somethingElse($file): void
    {
        Cabinet::somethingElse($file, to: $this);
    }

    public function anotherClass($file): void
    {
        Other::attach($file, to: $this, as: 'cover');
        static::another();
    }
}
