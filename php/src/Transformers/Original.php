<?php

namespace Cabinet\Transformers;

use Cabinet\Format;

/** What a transformer knows about the original image. */
final class Original
{
    public function __construct(
        /** A URL that the service can fetch: a URL of the stored file, or an external thumbnail. */
        public readonly string $url,
        /** The format of the original, when it is one of the variant formats. */
        public readonly ?Format $format = null,
    ) {}
}
