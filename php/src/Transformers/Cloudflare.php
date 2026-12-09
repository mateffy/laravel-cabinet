<?php

namespace Cabinet\Transformers;

use Cabinet\Fit;
use Cabinet\Spec;

/**
 * Variants made by Cloudflare Images, by URL:
 * `{zone}/cdn-cgi/image/width=320,height=320,fit=cover,format=webp/{original}`. Stores nothing.
 * As the Rust reference `src/transform/cloudflare.rs`.
 */
final class Cloudflare implements Transformer
{
    public function __construct(private readonly string $zone) {}

    public function url(Original $original, Spec $spec): string
    {
        $options = [];
        if ($spec->width !== null) {
            $options[] = "width={$spec->width}";
        }
        if ($spec->height !== null) {
            $options[] = "height={$spec->height}";
        }
        $options[] = match ($spec->fit) {
            Fit::Contain => 'fit=scale-down',
            Fit::Cover => 'fit=cover',
            Fit::Fill => 'fit=pad',
        };
        if ($spec->format !== null) {
            $options[] = "format={$spec->format->value}";
        }
        if ($spec->quality !== null) {
            $options[] = "quality={$spec->quality}";
        }

        return rtrim($this->zone, '/').'/cdn-cgi/image/'.implode(',', $options).'/'.$original->url;
    }

    public function make(string $bytes, Spec $spec): ?Made
    {
        return null;
    }

    public function makesFiles(): bool
    {
        return false;
    }
}
