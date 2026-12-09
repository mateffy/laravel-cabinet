<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Actions\ActionResult;
use Cabinet\Actions\ServerAction;
use Cabinet\Attributes\Variant as VariantAttribute;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\ExternalInfo;
use Cabinet\Format;
use Cabinet\Sources\Link;
use Cabinet\Sources\Scheme;
use Cabinet\Sources\Vimeo;
use Cabinet\Transformers\Cloudflare;
use Cabinet\Transformers\Imgproxy;
use Cabinet\Transformers\Native;
use Cabinet\Transformers\Original;
use Cabinet\Spec;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use PHPUnit\Framework\Attributes\Test;

/** The smaller builders and defaults of the actions, the sources, the formats and the transformers. */
final class SmallBuildersTest extends TestCase
{
    #[Test]
    public function a_server_action_can_be_renamed_and_made_many(): void
    {
        $action = ServerAction::make('archive', 'Archive')->label('Move to archive')->many();

        $this->assertTrue($action->isMany());
        $info = $action->info();
        $this->assertSame('archive', $info['name']);
        $this->assertSame('Move to archive', $info['label']);
        $this->assertTrue($info['many']);

        $action->many(false);
        $this->assertFalse($action->isMany());
    }

    #[Test]
    public function an_action_without_a_handler_refuses_to_run(): void
    {
        $action = ServerAction::make('archive', 'Archive');

        $this->expectException(\LogicException::class);
        $this->expectExceptionMessage('the action `archive` has no handler');
        $action->run($this->entries(), [], null);
    }

    #[Test]
    public function an_action_with_a_handler_answers(): void
    {
        $action = ServerAction::make('shout', 'Shout')->handle(fn () => ActionResult::make()->message('Shouted'));
        $result = $action->run($this->entries(), [], null);

        $this->assertSame('Shouted', $result->toArray()['message']);
    }

    #[Test]
    public function a_scheme_can_open_a_uri_with_its_own_url(): void
    {
        $scheme = Scheme::make('spotify')->open(fn (string $uri) => 'https://open.spotify.com/'.substr($uri, 8));

        $this->assertSame('https://open.spotify.com/track:1', $scheme->openUrl('spotify:track:1'));

        // A scheme with no opener opens the URI itself.
        $this->assertSame('spotify:track:1', Scheme::make('spotify')->openUrl('spotify:track:1'));
    }

    #[Test]
    public function a_link_to_a_scheme_with_an_opener_previews_the_opened_url(): void
    {
        $link = Link::make()->scheme(Scheme::make('figma')->kind(\Cabinet\Kind::Link)->open(fn (string $uri) => 'https://figma.com/file/'.substr($uri, 6)));

        $this->assertSame(['type' => 'link', 'url' => 'https://figma.com/file/1'], $link->preview('figma:1', new ExternalInfo)->toArray());
    }

    #[Test]
    public function a_title_of_a_uri_without_a_host_or_a_part_is_null(): void
    {
        $this->assertNull(Link::titleOf('spotify://'));
        $this->assertSame('abc', Link::titleOf('spotify:///abc/'));
    }

    #[Test]
    public function vimeo_resolves_its_title_through_oembed(): void
    {
        Http::fake(['vimeo.com/api/oembed.json*' => Http::response(['title' => 'A film', 'duration' => 90])]);

        $info = (new Vimeo)->resolve('76979871');

        $this->assertSame('A film', $info->title);
        $this->assertSame(90, $info->duration);
        $this->assertSame('https://vimeo.com/76979871', $info->url);
        Http::assertSent(fn ($request) => str_contains($request->url(), 'url=https%3A%2F%2Fvimeo.com%2F76979871'));
    }

    #[Test]
    public function a_format_of_a_mime_type(): void
    {
        $this->assertSame(Format::Webp, Format::ofMime('image/webp'));
        $this->assertSame(Format::Jpeg, Format::ofMime('image/jpeg'));
        $this->assertSame(Format::Jpeg, Format::ofMime('image/jpg'));
        $this->assertSame(Format::Png, Format::ofMime('image/png'));
        $this->assertSame(Format::Avif, Format::ofMime('image/avif'));
        $this->assertNull(Format::ofMime('application/pdf'));
    }

    #[Test]
    public function a_variant_attribute_makes_a_spec_of_each_size(): void
    {
        $this->assertSame([100, 50], [(new VariantAttribute(fill: [100, 50]))->spec()->width, (new VariantAttribute(fill: [100, 50]))->spec()->height]);
        $this->assertSame(200, (new VariantAttribute(height: 200))->spec()->height);
        $this->assertSame(300, (new VariantAttribute(width: 300))->spec()->width);
        $this->assertNull((new VariantAttribute)->spec()->width);
    }

    #[Test]
    public function a_variant_attribute_with_more_than_one_size_is_refused(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('a variant has one size');
        (new VariantAttribute(cover: [10, 10], width: 10))->spec();
    }

    #[Test]
    public function the_remote_transformers_make_no_files(): void
    {
        $this->assertNull((new Imgproxy('https://img.test'))->make('bytes', Spec::original()));
        $this->assertNull((new Cloudflare('zone'))->make('bytes', Spec::original()));
        $this->assertNull((new Native)->url(new Original('https://app.test/a.png'), Spec::original()));
        $this->assertFalse((new Imgproxy('https://img.test'))->makesFiles());
        $this->assertFalse((new Cloudflare('zone'))->makesFiles());
    }

    #[Test]
    public function the_native_transformer_reads_the_formats_it_writes(): void
    {
        $native = new Native;
        foreach ([Format::Png, Format::Jpeg, Format::Webp] as $format) {
            $made = $native->make($this->imageIn($format), Spec::original()->withFormat(Format::Png));
            $this->assertNotNull($made, $format->value);
        }

        // Bytes that are not an image are not made.
        $this->assertNull($native->make('not an image', Spec::original()));
        $this->assertNull($native->make('', Spec::original()));
    }

    #[Test]
    public function the_imgproxy_keys_must_be_hex(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('the imgproxy key and salt must be hex');
        (new Imgproxy('https://img.test'))->signed('not-hex', 'not-hex');
    }

    #[Test]
    public function the_credentials_refuse_a_broken_payload_and_a_missing_app_key(): void
    {
        try {
            \Cabinet\Connectors\Credentials::encrypt(['token' => 't'], 'short');
            $this->fail('a short nonce should have been refused');
        } catch (Misconfigured $error) {
            $this->assertStringContainsString('must be 12 bytes', $error->getMessage());
        }

        // A payload that decrypts to something that is not a JSON object.
        $key = \Cabinet\Connectors\Credentials::key();
        $nonce = random_bytes(12);
        $tag = '';
        $ciphertext = openssl_encrypt('not json', 'aes-256-gcm', $key, OPENSSL_RAW_DATA, $nonce, $tag, '', 16);
        try {
            \Cabinet\Connectors\Credentials::decrypt('cabinet1:'.base64_encode($nonce.$ciphertext.$tag));
            $this->fail('a payload that is not JSON should have been refused');
        } catch (Misconfigured $error) {
            $this->assertStringContainsString('are not a JSON object', $error->getMessage());
        }

        config(['app.key' => '']);
        $this->expectException(Misconfigured::class);
        $this->expectExceptionMessage('APP_KEY is not set');
        \Cabinet\Connectors\Credentials::key();
    }

    /** One entry in a folder, for the actions that ask for its folder. */
    private function entries(): \Illuminate\Database\Eloquent\Collection
    {
        $entry = new \Cabinet\Models\Entry;
        $entry->id = (new \Cabinet\Models\Entry)->newUniqueId();
        $entry->folder = 'inbox';
        $entry->name = 'a.txt';
        $entry->kind = \Cabinet\Kind::Text;
        $entry->source = 'disk';

        return new \Illuminate\Database\Eloquent\Collection([$entry]);
    }

    /** An image of `format`, as bytes. */
    private function imageIn(Format $format): string
    {
        $image = imagecreatetruecolor(8, 8);
        imagefilledrectangle($image, 0, 0, 7, 7, imagecolorallocate($image, 10, 20, 30));
        ob_start();
        match ($format) {
            Format::Jpeg => imagejpeg($image),
            Format::Webp => imagewebp($image),
            default => imagepng($image),
        };

        return (string) ob_get_clean();
    }
}
