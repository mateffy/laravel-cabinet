<?php

namespace Cabinet\Support;

/**
 * A web URL, parsed as the WHATWG URL standard does for `http` and `https`, so that sources read
 * URLs as the Rust reference does with the `url` crate: lowercase scheme and host, IDN hosts in
 * ASCII, a path of at least `/` with dot segments resolved and non-ASCII bytes percent-encoded.
 */
final class Url
{
    private function __construct(
        public readonly string $scheme,
        public readonly string $host,
        public readonly string $path,
        public readonly ?string $query,
    ) {}

    /** The scheme of a URI, lowercase, such as `https` or `spotify`, or `null` without one. */
    public static function scheme(string $uri): ?string
    {
        return preg_match('/^([a-zA-Z][a-zA-Z0-9+.\-]*):/', $uri, $match) === 1 ? strtolower($match[1]) : null;
    }

    /** An `http` or `https` URL with a host, or `null`. */
    public static function web(string $url): ?self
    {
        $url = trim($url, "\x00..\x20");
        $url = str_replace(["\t", "\n", "\r"], '', $url);
        $scheme = self::scheme($url);
        if ($scheme !== 'http' && $scheme !== 'https') {
            return null;
        }
        $rest = ltrim(substr($url, strlen($scheme) + 1), '/\\');
        $fragment = strpos($rest, '#');
        if ($fragment !== false) {
            $rest = substr($rest, 0, $fragment);
        }
        $end = strcspn($rest, '/\\?');
        $authority = substr($rest, 0, $end);
        $rest = substr($rest, $end);

        $at = strrpos($authority, '@');
        $host = $at === false ? $authority : substr($authority, $at + 1);
        if (preg_match('/^(.*?)(?::(\d*))?$/s', $host, $match) === 1) {
            $host = $match[1];
        }
        $host = self::host(rawurldecode($host));
        if ($host === null) {
            return null;
        }

        $query = null;
        $question = strpos($rest, '?');
        if ($question !== false) {
            $query = substr($rest, $question + 1);
            $rest = substr($rest, 0, $question);
        }

        return new self($scheme, $host, self::path($rest), $query);
    }

    /** The path segments without empty ones, as `path_segments` with the empty ones filtered out. */
    public function segments(): array
    {
        return array_values(array_filter(explode('/', $this->path), fn (string $segment) => $segment !== ''));
    }

    /** The first value of `key` in the query. */
    public function queryValue(string $key): ?string
    {
        if ($this->query === null) {
            return null;
        }
        foreach (explode('&', $this->query) as $pair) {
            [$name, $value] = array_pad(explode('=', $pair, 2), 2, '');
            if (urldecode($name) === $key) {
                return urldecode($value);
            }
        }

        return null;
    }

    private static function host(string $host): ?string
    {
        if ($host === '' || preg_match('/[\x00-\x20#%\/:<>?@\[\\\\\]^|]/', $host) === 1 && ! str_starts_with($host, '[')) {
            return null;
        }
        if (preg_match('/[^\x00-\x7f]/', $host) === 1) {
            $ascii = function_exists('idn_to_ascii') ? idn_to_ascii($host, IDNA_NONTRANSITIONAL_TO_ASCII, INTL_IDNA_VARIANT_UTS46) : false;
            if ($ascii === false) {
                return null;
            }
            $host = $ascii;
        }

        return strtolower($host);
    }

    private static function path(string $path): string
    {
        $path = str_replace('\\', '/', $path);
        $output = [];
        $segments = explode('/', ltrim($path, '/'));
        $last = count($segments) - 1;
        foreach ($segments as $index => $segment) {
            $dot = strtolower($segment);
            if ($dot === '.' || $dot === '%2e') {
                if ($index === $last) {
                    $output[] = '';
                }

                continue;
            }
            if (in_array($dot, ['..', '.%2e', '%2e.', '%2e%2e'], true)) {
                array_pop($output);
                if ($index === $last) {
                    $output[] = '';
                }

                continue;
            }
            $output[] = self::encode($segment);
        }

        return '/'.implode('/', $output);
    }

    private static function encode(string $segment): string
    {
        return preg_replace_callback(
            '/[\x00-\x20"#<>?`{}\x7f-\xff]/',
            fn (array $match) => '%'.strtoupper(bin2hex($match[0])),
            $segment,
        ) ?? $segment;
    }
}
