<?php

namespace Cabinet;

use JsonSerializable;

/** What a source found about an item. Every field is optional: a source does its best. */
final class ExternalInfo implements JsonSerializable
{
    public function __construct(
        /** The title, such as a video's. */
        public readonly ?string $title = null,
        /** Who made it, such as a channel. */
        public readonly ?string $author = null,
        /** The URL of a thumbnail image. */
        public readonly ?string $thumbnail = null,
        /** The length in seconds. */
        public readonly ?int $duration = null,
        /** Where to open it, such as the page of a video. */
        public readonly ?string $url = null,
    ) {}

    public static function fromArray(mixed $info): self
    {
        if (! is_array($info)) {
            return new self;
        }
        $string = fn (string $key) => isset($info[$key]) && is_string($info[$key]) ? $info[$key] : null;

        return new self(
            title: $string('title'),
            author: $string('author'),
            thumbnail: $string('thumbnail'),
            duration: isset($info['duration']) && is_numeric($info['duration']) ? (int) $info['duration'] : null,
            url: $string('url'),
        );
    }

    public function with(?string $title = null, ?string $thumbnail = null, ?string $url = null): self
    {
        return new self($title ?? $this->title, $this->author, $thumbnail ?? $this->thumbnail, $this->duration, $url ?? $this->url);
    }

    /** @return array{title: string|null, author: string|null, thumbnail: string|null, duration: int|null, url: string|null} */
    public function toArray(): array
    {
        return [
            'title' => $this->title,
            'author' => $this->author,
            'thumbnail' => $this->thumbnail,
            'duration' => $this->duration,
            'url' => $this->url,
        ];
    }

    public function jsonSerialize(): array
    {
        return $this->toArray();
    }
}
