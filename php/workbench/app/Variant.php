<?php

namespace Workbench\App;

use Cabinet\Attributes\Variant as Size;
use Cabinet\Format;
use Cabinet\Variants;

/** The image variants of the end-to-end app: `thumb` as WebP, `card` as JPEG. */
enum Variant: string implements Variants
{
    #[Size(cover: [64, 64], format: Format::Webp)]
    case Thumb = 'thumb';

    #[Size(contain: [200, 200], format: Format::Jpeg, quality: 70)]
    case Card = 'card';
}
