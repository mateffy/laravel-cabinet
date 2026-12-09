<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Cabinet\FolderPath;
use Cabinet\Kind;
use Cabinet\Preview;
use Cabinet\Support\Url;

/**
 * Videos on YouTube, by their 11-character ID. It asks the oEmbed endpoint of YouTube for the
 * title, and embeds with `youtube-nocookie.com`. As the Rust reference `src/sources/video.rs`.
 */
final class YouTube extends BaseSource
{
    public const NAME = 'youtube';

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
        $host = preg_replace('/^(m\.)+/', '', preg_replace('/^(www\.)+/', '', $url->host));
        $segments = $url->segments();
        $id = match ($host) {
            'youtu.be' => $segments[0] ?? null,
            'youtube.com', 'youtube-nocookie.com', 'music.youtube.com' => match ($segments[0] ?? null) {
                'watch' => $url->queryValue('v'),
                'shorts', 'embed', 'live', 'v' => $segments[1] ?? null,
                default => null,
            },
            default => null,
        };

        return $id !== null && $this->isValidId($id) ? $id : null;
    }

    public function isValidId(string $id): bool
    {
        return preg_match('/^[A-Za-z0-9_-]{11}$/', $id) === 1;
    }

    public function resolve(string $id): ExternalInfo
    {
        $info = Oembed::fetch('https://www.youtube.com/oembed', "https://www.youtube.com/watch?v={$id}");

        return new ExternalInfo(
            title: $info->title,
            author: $info->author,
            thumbnail: $info->thumbnail ?? "https://i.ytimg.com/vi/{$id}/hqdefault.jpg",
            duration: $info->duration,
            url: "https://www.youtube.com/watch?v={$id}",
        );
    }

    public function preview(string $id, ExternalInfo $info): Preview
    {
        return Preview::embed("https://www.youtube-nocookie.com/embed/{$id}", 16 / 9);
    }
}
