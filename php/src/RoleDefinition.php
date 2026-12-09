<?php

namespace Cabinet;

/** What a role is: one entry or a list, its rules, its limit, and what deleting an entry does. */
final class RoleDefinition
{
    public function __construct(
        public readonly string $name,
        public readonly bool $one = false,
        public readonly Rules $rules = new Rules,
        public readonly ?int $max = null,
        public readonly OnDelete $onDelete = OnDelete::Detach,
    ) {}
}
