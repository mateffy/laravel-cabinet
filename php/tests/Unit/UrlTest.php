<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Support\Url;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

/** The web-URL parser, as the WHATWG standard and the Rust reference read it. */
final class UrlTest extends TestCase
{
    #[Test]
    public function the_scheme_is_lowercase_or_null(): void
    {
        $this->assertSame('https', Url::scheme('HTTPS://example.com'));
        $this->assertSame('spotify', Url::scheme('Spotify:track:1'));
        $this->assertSame('a+b.c-d', Url::scheme('a+b.c-d://x'));
        $this->assertNull(Url::scheme('example.com/a'));
        $this->assertNull(Url::scheme(':a'));
        $this->assertNull(Url::scheme('1a://x'));
    }

    #[Test]
    public function a_web_url_is_split_into_scheme_host_path_and_query(): void
    {
        $url = Url::web('https://Example.COM:8443/a/b?x=1&y=%C3%BC#frag');
        $this->assertNotNull($url);
        $this->assertSame('https', $url->scheme);
        $this->assertSame('example.com', $url->host);
        $this->assertSame('/a/b', $url->path);
        $this->assertSame('x=1&y=%C3%BC', $url->query);
        $this->assertSame(['a', 'b'], $url->segments());
        $this->assertSame('1', $url->queryValue('x'));
        $this->assertSame('ü', $url->queryValue('y'));
        $this->assertNull($url->queryValue('z'));

        // The port is dropped, the user name is dropped with it, and a backslash is a slash.
        $this->assertSame('example.com', Url::web('http://user:secret@example.com/')?->host);
        $this->assertSame('/a/b', Url::web('http://example.com\\a\\b')?->path);

        // A fragment is not part of the path or the query.
        $url = Url::web('https://example.com/a?x=1#frag');
        $this->assertSame('/a', $url?->path);
        $this->assertSame('x=1', $url?->query);
    }

    #[Test]
    public function without_a_query_there_is_no_query_value(): void
    {
        $url = Url::web('https://example.com/a');
        $this->assertNotNull($url);
        $this->assertNull($url->query);
        $this->assertNull($url->queryValue('x'));
    }

    #[Test]
    public function a_url_that_is_not_web_http_is_refused(): void
    {
        $this->assertNull(Url::web('spotify:track:1'));
        $this->assertNull(Url::web('/a/b'));
        $this->assertNull(Url::web('https://'));
        $this->assertNull(Url::web('https://exa mple.com'));
        $this->assertNull(Url::web('https://exa%2fple.com'));
    }

    #[Test]
    public function an_idn_host_is_ascii_and_a_broken_one_is_refused(): void
    {
        $this->assertSame('xn--bcher-kva.example', Url::web('https://Bücher.example/a')?->host);
        // An IDN label that is too long cannot be converted.
        $this->assertNull(Url::web('https://'.str_repeat('ü', 100).'.example'));
    }

    #[Test]
    public function the_path_resolves_dot_segments(): void
    {
        $this->assertSame('/a/b', Url::web('https://example.com/a/./b')?->path);
        $this->assertSame('/b', Url::web('https://example.com/a/../b')?->path);
        $this->assertSame('/', Url::web('https://example.com/a/..')?->path);
        $this->assertSame('/a/', Url::web('https://example.com/a/.')?->path);
        $this->assertSame('/b', Url::web('https://example.com/a/%2e%2e/b')?->path);
        $this->assertSame('/b', Url::web('https://example.com/a/.%2e/b')?->path);
        $this->assertSame('/b', Url::web('https://example.com/a/%2e./b')?->path);
        $this->assertSame('/a/', Url::web('https://example.com/a/%2e')?->path);
        // A path that climbs above the root stays at the root.
        $this->assertSame('/b', Url::web('https://example.com/../../b')?->path);
    }

    #[Test]
    public function the_path_encodes_what_may_not_appear_in_a_segment(): void
    {
        $this->assertSame('/%C3%BCber', Url::web('https://example.com/über')?->path);
        $this->assertSame('/a%20b', Url::web('https://example.com/a b')?->path);
        $this->assertSame('/%22%3C%3E%7B%20%7D%60', Url::web('https://example.com/"<>{ }`')?->path);
        // A tab and a newline are removed from the URL before it is parsed.
        $this->assertSame('/ab', Url::web("https://example.com/a\tb\n")?->path);
    }

    #[Test]
    public function a_url_without_a_path_has_the_root(): void
    {
        $this->assertSame('/', Url::web('https://example.com')?->path);
        $this->assertSame('/', Url::web('https://example.com?x=1')?->path);
        $this->assertSame([], Url::web('https://example.com')?->segments());
    }
}
