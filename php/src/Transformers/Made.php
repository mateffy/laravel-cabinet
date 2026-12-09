<?php

namespace Cabinet\Transformers;

use Cabinet\Format;

/** A variant that a transformer made in the app. */
final class Made
{
    public function __construct(
        public readonly string $bytes,
        public readonly Format $format,
        public readonly int $width,
        public readonly int $height,
    ) {}
}
