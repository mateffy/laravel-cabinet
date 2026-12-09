<?php

namespace Cabinet\Models;

use Illuminate\Database\Eloquent\Model as Eloquent;

/**
 * The base of the models of cabinet's tables: string keys, integer Unix timestamps, and the
 * connection `CABINET_CONNECTION`.
 */
abstract class Model extends Eloquent
{
    public $incrementing = false;

    protected $keyType = 'string';

    protected $dateFormat = 'U';

    protected $guarded = [];

    public function getConnectionName()
    {
        return config('cabinet.connection') ?: parent::getConnectionName();
    }
}
