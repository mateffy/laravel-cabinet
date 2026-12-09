<?php

namespace Cabinet\Models;

use Illuminate\Database\Eloquent\Concerns\HasUlids;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/**
 * A use of an entry by a model, in a role, at a position. Use `$model->references($role)` to
 * change references; this model is for direct access to the table.
 *
 * @property string $id
 * @property string $entry_id
 * @property string $model_type
 * @property string $model_key
 * @property string $role
 * @property int $position
 */
class Reference extends Model
{
    use HasUlids;

    protected $table = 'cabinet_references';

    protected function casts(): array
    {
        return [
            'position' => 'integer',
        ];
    }

    /** @return BelongsTo<Entry, $this> */
    public function entry(): BelongsTo
    {
        return $this->belongsTo(Entry::class);
    }

    /** The model that uses the entry, found through the morph map. */
    public function model(): ?\Illuminate\Database\Eloquent\Model
    {
        $class = \Illuminate\Database\Eloquent\Relations\Relation::getMorphedModel($this->model_type);

        return $class === null ? null : $class::query()->whereKey($this->model_key)->first();
    }
}
