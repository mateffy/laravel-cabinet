<?php

namespace Cabinet\Sources;

use Cabinet\Kind;
use Closure;

/** A scheme that {@see Link} allows, such as `spotify`, with its kind and an optional embed. */
final class Scheme
{
    public readonly string $name;

    private Kind $kind = Kind::Link;

    private ?Closure $embed = null;

    private ?Closure $open = null;

    public function __construct(string $name)
    {
        $this->name = strtolower($name);
    }

    public static function make(string $name): self
    {
        return new self($name);
    }

    /** The kind of this scheme's links, such as `Kind::Audio` for music. */
    public function kind(?Kind $kind = null): Kind|self
    {
        if ($kind === null) {
            return $this->kind;
        }
        $this->kind = $kind;

        return $this;
    }

    /** The `https` URL of an embed for a URI, such as a player: `fn (string $uri): ?string`. */
    public function embed(Closure $embed): self
    {
        $this->embed = $embed;

        return $this;
    }

    /** The URL to open a URI with, if not the URI itself: `fn (string $uri): ?string`. */
    public function open(Closure $open): self
    {
        $this->open = $open;

        return $this;
    }

    public function embedUrl(string $uri): ?string
    {
        return $this->embed === null ? null : ($this->embed)($uri);
    }

    public function openUrl(string $uri): ?string
    {
        return $this->open === null ? $uri : ($this->open)($uri);
    }
}
