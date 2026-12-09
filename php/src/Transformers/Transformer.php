<?php

namespace Cabinet\Transformers;

use Cabinet\Spec;

/**
 * Makes image variants: by URL, such as imgproxy, or in the app, such as {@see Native}.
 */
interface Transformer
{
    /**
     * The URL of the variant `spec` of `original`, made by a service. `null` means that this
     * transformer makes variants in the app with `make()` instead.
     */
    public function url(Original $original, Spec $spec): ?string;

    /**
     * Makes the variant `spec` of the image `bytes` in the app. `null` means that it cannot,
     * such as for an SVG: then the URL of the variant is the original's.
     */
    public function make(string $bytes, Spec $spec): ?Made;

    /** Whether this transformer makes variants in the app. */
    public function makesFiles(): bool;
}
