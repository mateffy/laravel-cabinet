<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Cabinet\FolderPath;
use Cabinet\Kind;
use Cabinet\Preview;
use Cabinet\Support\Url;

/**
 * Videos on Vimeo, by their numeric ID. It asks the oEmbed endpoint of Vimeo for the title and
 * the thumbnail. As the Rust reference `src/sources/video.rs`.
 */
final class Vimeo extends BaseSource
{
    public const NAME = 'vimeo';

    public function name(): string
    {
        return self::NAME;
    }

    public function kind(string $id): Kind
    {
        return Kind::Video;
    }

    public function parse(string $url): ?string
    {
        $url = Url::web(FolderPath::trimUnicode($url));
        if ($url === null) {
            return null;
        }
        $host = preg_replace('/^(www\.)+/', '', $url->host);
        $segments = $url->segments();
        $id = match (true) {
            $host === 'vimeo.com' && $segments !== [] => end($segments),
            $host === 'player.vimeo.com' && ($segments[0] ?? null) === 'video' && isset($segments[1]) => $segments[1],
            default => null,
        };

        return $id !== null && $this->isValidId($id) ? $id : null;
    }

    public function isValidId(string $id): bool
    {
        return preg_match('/^[0-9]{1,20}$/', $id) === 1;
    }

    public function resolve(string $id): ExternalInfo
    {
        $info = Oembed::fetch('https://vimeo.com/api/oembed.json', "https://vimeo.com/{$id}");

        return $info->with(url: "https://vimeo.com/{$id}");
    }

    public function preview(string $id, ExternalInfo $info): Preview
    {
        return Preview::embed("https://player.vimeo.com/video/{$id}", 16 / 9);
    }
}
