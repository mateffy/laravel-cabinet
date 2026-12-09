<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Attributes\Reference;
use Cabinet\Kind;
use Cabinet\OnDelete;
use Cabinet\References;

enum ListingRef: string implements References
{
    #[Reference(one: true, accepts: [Kind::Image])]
    case Cover = 'cover';

    #[Reference(accepts: [Kind::Image, Kind::Video], max: 3)]
    case Gallery = 'gallery';

    #[Reference(one: true, accepts: [Kind::Pdf], onDelete: OnDelete::Restrict)]
    case Contract = 'contract';
}
