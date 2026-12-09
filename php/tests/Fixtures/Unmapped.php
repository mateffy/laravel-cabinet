<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Placeable;
use Illuminate\Database\Eloquent\Model;

/**
 * A placeable model that the test app does not register with `Cabinet::model()`, so it has no
 * morph alias: placing it is refused.
 */
class Unmapped extends Model implements Placeable
{
    protected $table = 'listings';

    protected $guarded = [];

    public $timestamps = false;

    public function recordKey(): string
    {
        return (string) $this->getKey();
    }

    public function recordTitle(): string
    {
        return (string) $this->title;
    }

    public function recordUrl(): ?string
    {
        return null;
    }
}
