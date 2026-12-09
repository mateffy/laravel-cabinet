<?php

namespace Cabinet\Tests\Conformance;

use Cabinet\Attributes\Variant as Size;
use Cabinet\Format;
use Cabinet\Variants;

/** The variants of the conformance fixture app. */
enum ContactVariant: string implements Variants
{
    /** 64 × 64 WebP. */
    #[Size(cover: [64, 64], format: Format::Webp)]
    case Thumb = 'thumb';
}
