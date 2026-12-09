<?php

namespace Cabinet\Support;

use Cabinet\Rules;

/** A fixed folder that an enum case declares. */
final class FixedFolder
{
    public function __construct(
        public readonly string $segment,
        public readonly string $label,
        public readonly Rules $rules,
        public readonly ?string $disk = null,
        public readonly ?string $validate = null,
    ) {}
}
