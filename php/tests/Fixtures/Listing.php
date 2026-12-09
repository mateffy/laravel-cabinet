<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\HasReferences;
use Cabinet\InteractsWithReferences;
use Cabinet\Placeable;
use Illuminate\Database\Eloquent\Model;

/** A listing that uses entries as its cover, its gallery and its contract. */
class Listing extends Model implements HasReferences, Placeable
{
    use InteractsWithReferences;

    public const REFERENCES = ListingRef::class;

    protected $guarded = [];

    public $timestamps = false;

    public function recordKey(): string
    {
        return (string) $this->getKey();
    }

    public function recordTitle(): string
    {
        return $this->title;
    }

    public function recordUrl(): ?string
    {
        return "/listings/{$this->getKey()}";
    }
}
