<?php

namespace Cabinet\Models;

use Cabinet\Casts\Json;
use Cabinet\FolderPath;
use Cabinet\Rules;

/**
 * A user folder, stored in `cabinet_folders`. Use {@see \Cabinet\Folder} to work with folders;
 * this model is for direct access to the table.
 *
 * @property string $path
 * @property string $parent
 * @property string $name
 * @property array|null $rules
 */
class Folder extends Model
{
    protected $table = 'cabinet_folders';

    protected $primaryKey = 'path';

    protected function casts(): array
    {
        return [
            'rules' => Json::class.':object',
        ];
    }

    public function folderPath(): FolderPath
    {
        return FolderPath::parse($this->path);
    }

    /** Its own rules, which narrow the rules that it inherits, or `null`. */
    public function ownRules(): ?Rules
    {
        return Rules::fromArray($this->rules);
    }
}
