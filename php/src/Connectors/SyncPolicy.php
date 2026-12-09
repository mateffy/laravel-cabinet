<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Entry;

/**
 * What the sync does with a remote entry when it changes or disappears. As specification section
 * 9.6. The entry's own `policy` overrides the connection's.
 */
final class SyncPolicy
{
    public const UPDATE = 'update';

    public const KEEP = 'keep';

    public const DETACH = 'detach';

    public const DELETE = 'delete';

    public function __construct(
        public readonly string $onChange = self::UPDATE,
        public readonly string $onDelete = self::KEEP,
    ) {}

    public static function default(): self
    {
        return new self;
    }

    /** A stored policy, with the defaults for unknown or missing values. */
    public static function fromArray(?array $policy): self
    {
        $onChange = $policy['on_change'] ?? null;
        $onDelete = $policy['on_delete'] ?? null;

        return new self(
            in_array($onChange, [self::UPDATE, self::KEEP], true) ? $onChange : self::UPDATE,
            in_array($onDelete, [self::KEEP, self::DETACH, self::DELETE], true) ? $onDelete : self::KEEP,
        );
    }

    /** The policy of an entry: its own when it has one, else its connection's. */
    public static function of(Entry $entry): self
    {
        return self::fromArray($entry->policy ?? $entry->connection?->policy);
    }

    /** @return array{on_change: string, on_delete: string} */
    public function toArray(): array
    {
        return ['on_change' => $this->onChange, 'on_delete' => $this->onDelete];
    }
}
