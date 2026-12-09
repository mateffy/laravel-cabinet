<?php

namespace Cabinet\Models;

use Cabinet\Casts\Json;
use Illuminate\Database\Eloquent\Concerns\HasUlids;

/**
 * One account of one connector, such as a SharePoint site, shown in a mount folder. Its
 * credentials are encrypted and never go to the browser.
 *
 * @property string $id
 * @property string $connector
 * @property string $name
 * @property string $mount
 * @property array $config
 * @property array|null $rules
 * @property array $policy
 * @property string $state
 */
class Connection extends Model
{
    use HasUlids;

    protected $table = 'cabinet_connections';

    protected $hidden = ['credentials'];

    protected function casts(): array
    {
        return [
            'config' => Json::class.':object',
            'rules' => Json::class.':object',
            'policy' => Json::class.':object',
            'synced_at' => 'datetime',
        ];
    }
}
