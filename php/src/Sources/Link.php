<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Cabinet\Kind;
use Cabinet\Preview;
use Cabinet\Support\Url;

/**
 * Links: a web page, or an ID in another app, such as `spotify:track:4uLU6hMCjMI75M1A2tKUQC`.
 * Only the URI is stored. `http` and `https` are allowed; allow other schemes with
 * {@see Link::scheme()}. Link never fetches the URI. As the Rust reference `src/sources/link.rs`.
 */
final class Link extends BaseSource
{
    public const NAME = 'link';

    private const MAX_URI = 512;

    private bool $web = true;

    /** @var list<Scheme> */
    private array $schemes = [];

    public static function make(): self
    {
        return new self;
    }

    public function name(): string
    {
        return self::NAME;
    }

    /** Links only with the added schemes, not web pages. */
    public function withoutWeb(): self
    {
        $this->web = false;

        return $this;
    }

    /** Allows URIs with `scheme`, such as `spotify:…` or `figma://…`. */
    public function scheme(Scheme|string $scheme): self
    {
        $this->schemes[] = is_string($scheme) ? new Scheme($scheme) : $scheme;

        return $this;
    }

    public function kind(string $id): Kind
    {
        return $this->schemeOf($id)?->kind() ?? Kind::Link;
    }

    public function parse(string $url): ?string
    {
        $uri = \Cabinet\FolderPath::trimUnicode($url);

        return $this->isValidId($uri) ? $uri : null;
    }

    public function isValidId(string $id): bool
    {
        if ($id === '' || strlen($id) > self::MAX_URI || preg_match('/[\p{Cc}\p{White_Space}]/u', $id) === 1) {
            return false;
        }
        if ($this->isWeb($id)) {
            return true;
        }

        return $this->schemeOf($id) !== null && substr($id, strpos($id, ':') + 1) !== '';
    }

    public function resolve(string $id): ExternalInfo
    {
        return new ExternalInfo(title: self::titleOf($id), url: $this->openUrl($id));
    }

    public function preview(string $id, ExternalInfo $info): Preview
    {
        $embed = $this->schemeOf($id)?->embedUrl($id);
        if ($embed !== null && str_starts_with($embed, 'https://')) {
            return Preview::embed($embed);
        }
        $url = $this->openUrl($id);

        return $url === null ? Preview::none() : Preview::link($url);
    }

    private function schemeOf(string $uri): ?Scheme
    {
        if (! str_contains($uri, ':')) {
            return null;
        }
        $name = strtolower(substr($uri, 0, strpos($uri, ':')));
        foreach ($this->schemes as $scheme) {
            if ($scheme->name === $name) {
                return $scheme;
            }
        }

        return null;
    }

    private function isWeb(string $uri): bool
    {
        return $this->web && Url::web($uri) !== null;
    }

    private function openUrl(string $id): ?string
    {
        if ($this->isWeb($id)) {
            return $id;
        }

        return $this->schemeOf($id)?->openUrl($id);
    }

    /** A title for a link that nobody named: the host and path of a web page, or the last part of a URI. */
    public static function titleOf(string $uri): ?string
    {
        $url = Url::web($uri);
        if ($url !== null) {
            $host = preg_replace('/^(www\.)+/', '', $url->host);

            return $host.rtrim($url->path, '/');
        }
        if (! str_contains($uri, ':')) {
            return null;
        }
        $rest = ltrim(substr($uri, strpos($uri, ':') + 1), '/');
        $parts = array_reverse(preg_split('/[:\/]/', $rest) ?: []);
        foreach ($parts as $part) {
            if ($part !== '') {
                return $part;
            }
        }

        return null;
    }
}
