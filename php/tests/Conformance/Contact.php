<?php

namespace Cabinet\Tests\Conformance;

use Cabinet\HasFolder;
use Cabinet\HasReferences;
use Cabinet\InteractsWithFolder;
use Cabinet\InteractsWithReferences;
use Cabinet\Placeable;
use Illuminate\Database\Eloquent\Model;

/** A contact of the conformance fixture app: folders, roles and a record. */
class Contact extends Model implements HasFolder, HasReferences, Placeable
{
    use InteractsWithFolder;
    use InteractsWithReferences;

    public const BASE = 'contacts';

    public const FOLDERS = ContactFolders::class;

    public const REFERENCES = ContactRefs::class;

    protected $guarded = [];

    public $timestamps = false;

    public function folderLabel(): string
    {
        return $this->name;
    }

    public static function listForFolder(): iterable
    {
        return static::query()->orderBy('id')->get();
    }

    public function recordKey(): string
    {
        return (string) $this->getKey();
    }

    public function recordTitle(): string
    {
        return $this->name;
    }

    public function recordUrl(): ?string
    {
        return "/contacts/{$this->getKey()}";
    }
}
