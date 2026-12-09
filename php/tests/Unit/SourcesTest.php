<?php

namespace Cabinet\Tests\Unit;

use Cabinet\ExternalInfo;
use Cabinet\Kind;
use Cabinet\Sources\Link;
use Cabinet\Sources\Scheme;
use Cabinet\Sources\Vimeo;
use Cabinet\Sources\YouTube;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class SourcesTest extends TestCase
{
    private function spotify(): Link
    {
        return Link::make()->scheme(Scheme::make('spotify')->kind(Kind::Audio)->embed(function (string $uri) {
            $parts = preg_split('/[:\/]/', $uri);

            return 'https://open.spotify.com/embed/track/'.end($parts);
        }));
    }

    #[Test]
    public function youtube_links(): void
    {
        foreach ([
            'https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10',
            'https://youtu.be/dQw4w9WgXcQ',
            'https://m.youtube.com/shorts/dQw4w9WgXcQ',
            'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ',
            'https://www.youtube.com/live/dQw4w9WgXcQ?feature=share',
            'HTTPS://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ',
        ] as $url) {
            $this->assertSame('dQw4w9WgXcQ', (new YouTube)->parse($url), $url);
        }
        $this->assertNull((new YouTube)->parse('https://example.com/watch?v=dQw4w9WgXcQ'));
        $this->assertNull((new YouTube)->parse('https://youtu.be/short'));
        $this->assertNull((new YouTube)->parse('javascript://youtu.be/dQw4w9WgXcQ'));
        $this->assertSame(['type' => 'embed', 'url' => 'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ', 'aspect' => 16 / 9], (new YouTube)->preview('dQw4w9WgXcQ', new ExternalInfo)->toArray());
    }

    #[Test]
    public function vimeo_links(): void
    {
        $this->assertSame('76979871', (new Vimeo)->parse('https://vimeo.com/76979871'));
        $this->assertSame('76979871', (new Vimeo)->parse('https://player.vimeo.com/video/76979871'));
        $this->assertNull((new Vimeo)->parse('https://vimeo.com/channels/staff'));
    }

    #[Test]
    public function web_links_and_allowed_schemes_only(): void
    {
        $link = $this->spotify();
        $this->assertSame('https://example.com/a', $link->parse(' https://example.com/a '));
        $this->assertNotNull($link->parse('spotify:track:4uLU6hMCjMI75M1A2tKUQC'));
        $this->assertNotNull($link->parse('spotify://track/4uLU6hMCjMI75M1A2tKUQC'));
        $this->assertNull($link->parse('javascript:alert(1)'));
        $this->assertNull($link->parse('spotify:'));
        $this->assertNull($link->parse('figma://file/1'));
        $this->assertNull($link->parse('https://exa mple.com'));
        $this->assertNull($link->parse('https://'));
        $this->assertNull(Link::make()->withoutWeb()->parse('https://example.com'));
    }

    #[Test]
    public function custom_schemes_have_their_kind_and_embed(): void
    {
        $link = $this->spotify();
        $id = 'spotify:track:4uLU6hMCjMI75M1A2tKUQC';
        $this->assertSame(Kind::Audio, $link->kind($id));
        $this->assertSame(['type' => 'embed', 'url' => 'https://open.spotify.com/embed/track/4uLU6hMCjMI75M1A2tKUQC', 'aspect' => null], $link->preview($id, new ExternalInfo)->toArray());
        $this->assertSame(Kind::Link, $link->kind('https://example.com'));
        $this->assertSame(['type' => 'link', 'url' => 'https://example.com'], $link->preview('https://example.com', new ExternalInfo)->toArray());
    }

    #[Test]
    public function titles_without_fetching(): void
    {
        $this->assertSame('example.com/docs', Link::titleOf('https://www.example.com/docs/'));
        $this->assertSame('example.com', Link::titleOf('https://example.com'));
        $this->assertSame('example.com/%C3%BCber', Link::titleOf('https://example.com/über'));
        $this->assertSame('xn--bcher-kva.example/a', Link::titleOf('https://Bücher.example/a'));
        $this->assertSame('abc', Link::titleOf('spotify:track:abc'));
        $this->assertSame('abc', Link::titleOf('spotify://track/abc'));
    }
}
