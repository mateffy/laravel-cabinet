<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Placeable;
use Illuminate\Database\Eloquent\Model;

/** A contract that can be placed in folders. */
class Contract extends Model implements Placeable
{
    protected $guarded = [];

    public $timestamps = false;

    public function recordKey(): string
    {
        return (string) $this->getKey();
    }

    public function recordTitle(): string
    {
        return "Contract #{$this->getKey()}";
    }

    public function recordUrl(): ?string
    {
        return "/contracts/{$this->getKey()}";
    }
}
