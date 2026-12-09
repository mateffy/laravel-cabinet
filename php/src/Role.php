<?php

namespace Cabinet;

use BackedEnum;
use Cabinet\Attributes\Reference as ReferenceAttribute;
use Cabinet\Events\BeforeEvent;
use Cabinet\Events\Referenced;
use Cabinet\Events\Referencing;
use Cabinet\Events\Unreferenced;
use Cabinet\Exceptions\EntryInUse;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Http\Access;
use Cabinet\Models\Entry;
use Cabinet\Models\Reference;
use Cabinet\Support\Enums;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Http\Request;
use InvalidArgumentException;

/**
 * The entries of one model in one role: `$listing->references(ListingRef::Cover)`. The entries
 * stay in their home folders; a reference only points to an entry. As the Rust reference
 * `ReferenceSet` in `src/references.rs`.
 */
final class Role
{
    public readonly string $name;

    private function __construct(
        private readonly Model $model,
        public readonly RoleDefinition $definition,
    ) {
        $this->name = $definition->name;
    }

    /** The role `role` of `model`. A string role that the enum of the model does not declare has no rules. */
    public static function of(Model $model, References|string $role): self
    {
        if ($model->getMorphClass() === $model::class) {
            throw new InvalidArgumentException(sprintf('the model `%s` has references, but no morph alias; add it to `Relation::enforceMorphMap([...])`', $model::class));
        }

        return new self($model, self::definition($model::class, $role));
    }

    /** The definition of `role` of the model with the morph alias `type`. */
    public static function definitionFor(string $type, string $role): RoleDefinition
    {
        $class = Relation::getMorphedModel($type);

        return $class === null ? new RoleDefinition($role) : self::definition($class, $role);
    }

    private static function definition(string $class, References|string $role): RoleDefinition
    {
        if (is_string($role)) {
            $enum = defined("{$class}::REFERENCES") ? constant("{$class}::REFERENCES") : null;
            $case = is_string($enum) && is_subclass_of($enum, BackedEnum::class) ? $enum::tryFrom($role) : null;
            if ($case === null) {
                return new RoleDefinition($role);
            }
            $role = $case;
        }
        $attribute = Enums::attribute($role, ReferenceAttribute::class) ?? new ReferenceAttribute;

        return new RoleDefinition((string) $role->value, $attribute->one, $attribute->rules(), $attribute->max, $attribute->onDelete);
    }

    // Reading.

    /** @return Collection<int, Reference> */
    public function all(): Collection
    {
        return $this->query()->get();
    }

    /** @return list<string> */
    public function ids(): array
    {
        return $this->query()->pluck('entry_id')->all();
    }

    /** @return Collection<int, Entry> */
    public function entries(): Collection
    {
        $ids = $this->ids();
        $found = Entry::query()->whereIn('id', $ids)->get()->keyBy('id');

        return new Collection(array_values(array_filter(array_map(fn (string $id) => $found[$id] ?? null, $ids))));
    }

    public function first(): ?Entry
    {
        return $this->entries()->first();
    }

    /** The URL of `variant` of the image of the first entry. */
    public function firstUrl(BackedEnum|string $variant): ?string
    {
        return $this->first()?->url($variant);
    }

    // Changing.

    /**
     * Adds `entry`: at the end of a list, or in place of the entry of a `one` role. An entry that
     * is in the role already stays where it is.
     */
    public function attach(Entry|string $entry): void
    {
        $entry = self::entry($entry);
        $current = $this->all();
        if ($current->contains('entry_id', $entry->id)) {
            return;
        }
        $ids = $this->definition->one ? [] : $current->pluck('entry_id')->all();
        $ids[] = $entry->id;
        $this->apply($current, $ids, [$entry]);
    }

    /**
     * Makes the role hold exactly these entries, in this order.
     *
     * @param  iterable<Entry|string>  $entries
     */
    public function sync(iterable $entries): void
    {
        $ids = [];
        foreach ($entries as $entry) {
            $id = $entry instanceof Entry ? $entry->id : (string) $entry;
            if (! in_array($id, $ids, true)) {
                $ids[] = $id;
            }
        }
        $found = Entry::query()->whereIn('id', $ids)->get()->keyBy('id');
        foreach ($ids as $id) {
            if (! isset($found[$id])) {
                throw new EntryNotFound($id);
            }
        }
        $this->apply($this->all(), $ids, $found->values()->all());
    }

    /** Like `attach()`, for an entry that a request names: the user must be allowed to view its home folder. */
    public function attachFor(Request $request, Entry|string $entry): void
    {
        $entry = self::entry($entry);
        Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        $this->attach($entry);
    }

    /**
     * Like `sync()`, for entry IDs that a request sends, such as the value of a `FileInput`: the
     * user must be allowed to view the home folder of each entry.
     *
     * @param  iterable<string>  $ids
     */
    public function syncFor(Request $request, iterable $ids): void
    {
        $ids = [...$ids];
        foreach (Entry::query()->whereIn('id', $ids)->get() as $entry) {
            Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        }
        $this->sync($ids);
    }

    /** Removes `entry` from the role. The entry stays in its folder. */
    public function detach(Entry|string $entry): void
    {
        $id = $entry instanceof Entry ? $entry->id : $entry;
        $removed = $this->query()->where('entry_id', $id)->get();
        foreach ($removed as $reference) {
            $reference->delete();
            event(new Unreferenced($reference));
        }
    }

    /** Removes every entry from the role. */
    public function clear(): void
    {
        $this->sync([]);
    }

    /**
     * Checks the limit and the rules, asks the listeners of `Referencing`, and stores `ids` as
     * the entries of the role. Only the entries that are new in the role are checked.
     *
     * @param  Collection<int, Reference>  $current
     * @param  list<string>  $ids
     * @param  list<Entry>  $entries
     */
    private function apply(Collection $current, array $ids, array $entries): void
    {
        $limit = $this->definition->one ? 1 : $this->definition->max;
        if ($limit !== null && count($ids) > $limit) {
            throw new Rejected($this->definition->one
                ? "the role {$this->name} holds one entry"
                : "the role {$this->name} holds at most {$limit} entries");
        }
        $existing = $current->keyBy('entry_id');
        $added = array_values(array_filter($entries, fn (Entry $entry) => ! isset($existing[$entry->id])));
        foreach ($added as $entry) {
            $refusal = $this->definition->rules->refusal($entry->kind, $entry->source, $entry->bytesSize());
            if ($refusal !== null) {
                throw new Rejected($refusal);
            }
        }
        foreach ($added as $entry) {
            BeforeEvent::ask(new Referencing($entry, $this->model->getMorphClass(), (string) $this->model->getKey(), $this->name));
        }
        $removed = $current->filter(fn (Reference $reference) => ! in_array($reference->entry_id, $ids, true));
        $stored = Reference::query()->getConnection()->transaction(function () use ($ids, $existing, $removed) {
            if ($removed->isNotEmpty()) {
                Reference::query()->whereIn('id', $removed->modelKeys())->delete();
            }
            $stored = [];
            foreach ($ids as $position => $id) {
                $reference = $existing[$id] ?? null;
                if ($reference === null) {
                    $stored[] = Reference::query()->create([
                        'entry_id' => $id,
                        'model_type' => $this->model->getMorphClass(),
                        'model_key' => (string) $this->model->getKey(),
                        'role' => $this->name,
                        'position' => $position,
                    ]);
                } elseif ($reference->position !== $position) {
                    $reference->update(['position' => $position]);
                }
            }

            return $stored;
        });
        foreach ($removed as $reference) {
            event(new Unreferenced($reference));
        }
        foreach ($stored as $reference) {
            event(new Referenced($reference));
        }
    }

    /** @return Builder<Reference> */
    private function query(): Builder
    {
        return Reference::query()
            ->where('model_type', $this->model->getMorphClass())
            ->where('model_key', (string) $this->model->getKey())
            ->where('role', $this->name)
            ->orderBy('position')
            ->orderBy('id');
    }

    private static function entry(Entry|string $entry): Entry
    {
        return $entry instanceof Entry ? $entry : (Entry::query()->find($entry) ?? throw new EntryNotFound($entry));
    }

    // References of entries.

    /**
     * Refuses to delete `entries` when a model that exists uses one of them in a role with
     * `OnDelete::Restrict`.
     *
     * @param  iterable<Entry>  $entries
     */
    public static function checkRestrict(iterable $entries): void
    {
        $ids = [];
        foreach ($entries as $entry) {
            $ids[] = $entry->id;
        }
        if ($ids === []) {
            return;
        }
        $references = Reference::query()->whereIn('entry_id', $ids)
            ->orderBy('model_type')->orderBy('model_key')->orderBy('role')->orderBy('position')->get();
        foreach ($references as $reference) {
            if (self::definitionFor($reference->model_type, $reference->role)->onDelete !== OnDelete::Restrict) {
                continue;
            }
            $model = $reference->model();
            if ($model !== null) {
                $title = $model instanceof HasReferences ? $model->referenceTitle() : null;

                throw new EntryInUse($title ?? "{$reference->model_type} {$reference->model_key}", $reference->role);
            }
        }
    }

    /** The reference as the HTTP API gives it: `ReferenceData`. */
    public static function data(Reference $reference): array
    {
        $model = $reference->model();

        return [
            'model_type' => $reference->model_type,
            'model_key' => $reference->model_key,
            'role' => $reference->role,
            'position' => $reference->position,
            'title' => $model instanceof HasReferences ? $model->referenceTitle() : null,
            'url' => $model instanceof HasReferences ? $model->referenceUrl() : null,
        ];
    }
}
