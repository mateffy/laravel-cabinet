<?php

namespace App\Models;

use Cabinet\HasReferences;
use Cabinet\InteractsWithReferences;
use Illuminate\Database\Eloquent\Model;

final class Post extends Model implements HasReferences
{
    use InteractsWithReferences;

    public function thumbnail(): void
    {
        $this->references('thumbnail')->attach(1);
    }
}
