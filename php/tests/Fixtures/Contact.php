<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\HasFolder;
use Cabinet\InteractsWithFolder;
use Illuminate\Database\Eloquent\Model;

/** A contact with fixed folders at `crm/contacts/{id}`. */
class Contact extends Model implements HasFolder
{
    use InteractsWithFolder;

    public const BASE = 'crm/contacts';

    public const FOLDERS = ContactFolder::class;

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
}
