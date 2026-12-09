<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Format;
use Cabinet\Spec;
use Cabinet\Transformers\Cloudflare;
use Cabinet\Transformers\Imgproxy;
use Cabinet\Transformers\Native;
use Cabinet\Transformers\Original;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class TransformersTest extends TestCase
{
    private const KEY = '943b421c9eb07c830af81030552c86009268de4e532ba2ee2eab8247c6da0881';

    private const SALT = '520f986b998545b4785e0defbc4f3c1203f22de2374a3d53cb7a7fe9fea309c5';

    #[Test]
    public function imgproxy_signs_with_hmac_sha256_over_the_salt_and_the_path(): void
    {
        $imgproxy = (new Imgproxy('https://img.example.com/'))->signed(self::KEY, self::SALT);
        $path = '/rs:fill:300:400:0/g:sm/aHR0cDovL2V4YW1w/bGUuY29tL2ltYWdl/cy9jdXJpb3NpdHku/anBn.png';
        $this->assertSame('90UxdwGRAI2bpLSHKkZculJau5ahfxfS0h3fMuQAf40', $imgproxy->sign($path));
        $this->assertSame('insecure', (new Imgproxy('https://img.example.com'))->sign($path));
        $url = $imgproxy->url(new Original('http://img.example.com/pretty/image.jpg'), Spec::cover(300, 400)->withFormat(Format::Png));
        $this->assertStringStartsWith('https://img.example.com/', $url);
        $this->assertStringContainsString('/rs:fill:300:400/', $url);
        $this->assertStringEndsWith('.png', $url);
        $this->assertStringNotContainsString('insecure', $url);
    }

    #[Test]
    public function unsigned_imgproxy_urls_say_so(): void
    {
        $url = (new Imgproxy('https://img.example.com'))->url(new Original('https://cdn.example.com/a.jpg'), Spec::width(200)->withQuality(70));
        $this->assertSame('https://img.example.com/insecure/rs:fit:200:0/q:70/aHR0cHM6Ly9jZG4uZXhhbXBsZS5jb20vYS5qcGc', $url);
        $jpeg = (new Imgproxy('https://img.example.com'))->url(new Original('https://cdn.example.com/a.jpg'), Spec::fill(10, 20)->withFormat(Format::Jpeg));
        $this->assertSame('https://img.example.com/insecure/rs:force:10:20/aHR0cHM6Ly9jZG4uZXhhbXBsZS5jb20vYS5qcGc.jpeg', $jpeg);
    }

    #[Test]
    public function cloudflare_builds_urls(): void
    {
        $url = (new Cloudflare('https://example.com/'))->url(
            new Original('https://example.com/storage/a.jpg'),
            Spec::cover(320, 320)->withFormat(Format::Webp)->withQuality(80),
        );
        $this->assertSame('https://example.com/cdn-cgi/image/width=320,height=320,fit=cover,format=webp,quality=80/https://example.com/storage/a.jpg', $url);
        $contain = (new Cloudflare('https://example.com'))->url(new Original('https://x.test/a.png'), Spec::width(100));
        $this->assertSame('https://example.com/cdn-cgi/image/width=100,fit=scale-down/https://x.test/a.png', $contain);
    }

    #[Test]
    public function native_covers_and_converts(): void
    {
        $made = (new Native)->make(self::png(400, 200), Spec::cover(100, 100)->withFormat(Format::Webp));
        $this->assertSame([100, 100], [$made->width, $made->height]);
        $this->assertSame(Format::Webp, $made->format);
        $this->assertSame('image/webp', \Cabinet\Support\Files::sniff($made->bytes));
    }

    #[Test]
    public function native_contains_as_jpeg(): void
    {
        $made = (new Native)->make(self::png(400, 200), Spec::contain(100, 100)->withFormat(Format::Jpeg)->withQuality(60));
        $this->assertSame([100, 50], [$made->width, $made->height]);
        $this->assertSame('image/jpeg', \Cabinet\Support\Files::sniff($made->bytes));
        $avif = (new Native)->make(self::png(40, 20), Spec::width(10)->withFormat(Format::Avif));
        $this->assertSame(Format::Webp, $avif->format);
        $this->assertSame([10, 5], [$avif->width, $avif->height]);
    }

    #[Test]
    public function native_skips_what_it_cannot_read_or_is_too_large(): void
    {
        $this->assertNull((new Native)->make('not an image', Spec::width(10)));
        $this->assertNull((new Native)->make(substr(self::png(20, 20), 0, 40), Spec::width(10)));
        $this->assertNull((new Native)->maxPixels(100)->make(self::png(20, 20), Spec::width(10)));
    }

    private static function png(int $width, int $height): string
    {
        $image = imagecreatetruecolor($width, $height);
        ob_start();
        imagepng($image);

        return (string) ob_get_clean();
    }
}
