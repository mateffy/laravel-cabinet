<?php

namespace Workbench\App;

use Cabinet\HasFolder;
use Cabinet\HasReferences;
use Cabinet\InteractsWithFolder;
use Cabinet\InteractsWithReferences;
use Illuminate\Database\Eloquent\Model;

/**
 * The one model of the end-to-end app: a contact with the fixed folders at `contacts/{id}` and the
 * roles of {@see ContactReference}. Its morph alias is `contact`.
 */
final class Contact extends Model implements HasFolder, HasReferences
{
    use InteractsWithFolder;
    use InteractsWithReferences;

    public const BASE = 'contacts';

    public const FOLDERS = ContactFolder::class;

    public const REFERENCES = ContactReference::class;

    protected $guarded = [];

    public $timestamps = false;

    protected $keyType = 'string';

    public $incrementing = false;

    public function referenceTitle(): ?string
    {
        return $this->name;
    }

    public function referenceUrl(): ?string
    {
        return "/contacts/{$this->getKey()}";
    }
}
