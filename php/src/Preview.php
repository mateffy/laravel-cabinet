<?php

namespace Cabinet;

use JsonSerializable;

/** How the browser shows an entry. */
final class Preview implements JsonSerializable
{
    private function __construct(private readonly array $data) {}

    public static function image(string $url): self
    {
        return new self(['type' => 'image', 'url' => $url]);
    }

    public static function video(string $url, string $mime): self
    {
        return new self(['type' => 'video', 'url' => $url, 'mime' => $mime]);
    }

    public static function audio(string $url, string $mime): self
    {
        return new self(['type' => 'audio', 'url' => $url, 'mime' => $mime]);
    }

    public static function pdf(string $url): self
    {
        return new self(['type' => 'pdf', 'url' => $url]);
    }

    /** An embed from the source's own template, such as a player. Always an `https` URL. */
    public static function embed(string $url, ?float $aspect = null): self
    {
        return new self(['type' => 'embed', 'url' => $url, 'aspect' => $aspect]);
    }

    public static function link(string $url): self
    {
        return new self(['type' => 'link', 'url' => $url]);
    }

    public static function none(): self
    {
        return new self(['type' => 'none']);
    }

    public function type(): string
    {
        return $this->data['type'];
    }

    public function url(): ?string
    {
        return $this->data['url'] ?? null;
    }

    public function toArray(): array
    {
        return $this->data;
    }

    public function jsonSerialize(): array
    {
        return $this->data;
    }
}
