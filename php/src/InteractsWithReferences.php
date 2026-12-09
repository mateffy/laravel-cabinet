<?php

namespace Cabinet;

use Cabinet\Models\Reference;
use Illuminate\Database\Eloquent\SoftDeletes;

/**
 * The references of an Eloquent model. Deleting the model removes its references.
 */
trait InteractsWithReferences
{
    public static function bootInteractsWithReferences(): void
    {
        $event = in_array(SoftDeletes::class, class_uses_recursive(static::class), true) ? 'forceDeleted' : 'deleted';
        static::registerModelEvent($event, function (self $model) {
            $model->clearReferences();
        });
    }

    public function references(References|string $role): Role
    {
        return Role::of($this, $role);
    }

    /** Removes every reference of this model, in all roles. */
    public function clearReferences(): void
    {
        $references = Reference::query()
            ->where('model_type', $this->getMorphClass())
            ->where('model_key', (string) $this->getKey())
            ->get();
        foreach ($references as $reference) {
            $reference->delete();
            event(new Events\Unreferenced($reference));
        }
    }

    public function referenceTitle(): ?string
    {
        return $this instanceof Placeable ? $this->recordTitle() : null;
    }

    public function referenceUrl(): ?string
    {
        return $this instanceof Placeable ? $this->recordUrl() : null;
    }
}
