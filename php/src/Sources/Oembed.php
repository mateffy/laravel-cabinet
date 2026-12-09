<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Illuminate\Support\Facades\Http;
use Throwable;

/**
 * oEmbed: one way to ask many sites about a URL. Use it in a source of your own:
 *
 * ```php
 * public function resolve(string $id): ExternalInfo
 * {
 *     return Oembed::fetch('https://www.loom.com/v1/oembed', "https://www.loom.com/share/{$id}");
 * }
 * ```
 */
final class Oembed
{
    /**
     * What `endpoint` says about `url`. Only `https` endpoints are asked. Any failure gives an
     * empty result, so that the item can still be added.
     */
    public static function fetch(string $endpoint, string $url): ExternalInfo
    {
        if (! str_starts_with($endpoint, 'https://')) {
            return new ExternalInfo;
        }
        try {
            $response = Http::timeout(5)->acceptJson()->get($endpoint, ['url' => $url, 'format' => 'json']);
        } catch (Throwable) {
            return new ExternalInfo;
        }
        $found = $response->successful() ? $response->json() : null;
        if (! is_array($found)) {
            return new ExternalInfo;
        }
        $string = fn (string $key) => isset($found[$key]) && is_string($found[$key]) ? $found[$key] : null;
        $thumbnail = $string('thumbnail_url');
        $duration = $found['duration'] ?? null;

        return new ExternalInfo(
            title: $string('title'),
            author: $string('author_name'),
            thumbnail: $thumbnail !== null && str_starts_with($thumbnail, 'https://') ? $thumbnail : null,
            duration: is_numeric($duration) && is_finite((float) $duration) && $duration >= 0 && $duration < 4294967295 ? (int) round((float) $duration) : null,
            url: $url,
        );
    }
}
