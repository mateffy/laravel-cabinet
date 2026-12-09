<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Attributes\Variant as Size;
use Cabinet\Format;
use Cabinet\Variants;

enum Variant: string implements Variants
{
    #[Size(cover: [64, 64], format: Format::Webp)]
    case Thumb = 'thumb';

    #[Size(contain: [200, 200], format: Format::Jpeg, quality: 70)]
    case Card = 'card';

    #[Size(width: 400)]
    case Large = 'wide';
}
