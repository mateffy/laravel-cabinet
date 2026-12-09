<?php

namespace Cabinet\Events;

/** After a variant of `entry_id` is made and stored at `path`. As the Rust reference `events::VariantMade`. */
final class VariantMade
{
    public function __construct(
        public readonly string $entry_id,
        public readonly string $variant,
        public readonly string $path,
    ) {}
}
