<?php

namespace Cabinet\Tests\Conformance;

use Cabinet\Attributes\Reference;
use Cabinet\Kind;
use Cabinet\OnDelete;
use Cabinet\References;

/** The roles of the conformance fixture app: `cover`, `gallery` and `contract`. */
enum ContactRefs: string implements References
{
    /** One image. */
    #[Reference(one: true, accepts: [Kind::Image])]
    case Cover = 'cover';

    /** Up to three images. */
    #[Reference(accepts: [Kind::Image], max: 3)]
    case Gallery = 'gallery';

    /** One PDF, which can't be deleted while it is attached. */
    #[Reference(one: true, accepts: [Kind::Pdf], onDelete: OnDelete::Restrict)]
    case Contract = 'contract';
}
