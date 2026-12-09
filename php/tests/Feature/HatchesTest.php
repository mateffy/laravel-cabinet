<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Facades\Cabinet;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Variant;
use Cabinet\Transformers\Cloudflare;
use Cabinet\Transformers\Imgproxy;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class HatchesTest extends TestCase
{
    #[Test]
    public function apps_can_change_the_layout_and_the_tenant_prefix(): void
    {
        Cabinet::tenantPrefixUsing(fn () => 'tenants/acme');
        $entry = Folder::at('inbox')->addBytes('a.pdf', self::PDF);
        $this->assertSame("tenants/acme/cabinet/{$entry->id}/original.pdf", $entry->path);

        Cabinet::layoutUsing(fn (Entry $entry, string $file) => "by-kind/{$entry->kind->value}/{$entry->id}-{$file}");
        $photo = Folder::at('inbox')->addBytes('a.png', self::png(10, 10));
        $this->assertSame("by-kind/image/{$photo->id}-original.png", $photo->path);
        $this->assertSame("by-kind/image/{$photo->id}-thumb.webp", $photo->makeVariant('thumb')['path']);
        Storage::disk('local')->assertExists($photo->path);
    }

    #[Test]
    public function apps_can_change_the_kind_detection_and_add_extra_fields(): void
    {
        Cabinet::kindUsing(fn (string $mime, string $name) => str_ends_with($name, '.dwg') ? Kind::Document : Kind::ofFile($mime, $name));
        Cabinet::extraUsing(fn (Entry $entry) => ['starred' => $entry->name === 'plan.dwg']);
        $entry = Folder::at('inbox')->addBytes('plan.dwg', 'AC1032');
        $this->assertSame(Kind::Document, $entry->kind);
        $this->getJson("/cabinet/entries/{$entry->id}")->assertJsonPath('entry.extra', ['starred' => true]);
    }

    #[Test]
    public function url_transformers_give_variant_urls(): void
    {
        Http::fake();
        Cabinet::transformer(new Imgproxy('https://img.example.com'));
        $photo = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(8, 8));
        $this->assertStringStartsWith('https://img.example.com/insecure/rs:fill:64:64/', $photo->url(Variant::Thumb));
        $this->assertStringEndsWith('.webp', $photo->url(Variant::Thumb));
        $this->get("/cabinet/entries/{$photo->id}/variants/thumb")->assertRedirectContains('https://img.example.com/insecure/');

        Cabinet::transformer(new Cloudflare('https://cdn.example.com'));
        $video = $this->acme()->files(ContactFolder::Videos)->addExternal('youtube', 'dQw4w9WgXcQ');
        $this->assertSame(
            'https://cdn.example.com/cdn-cgi/image/width=64,height=64,fit=cover,format=webp/https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg',
            $video->url(Variant::Thumb),
        );
    }

    #[Test]
    public function without_a_transformer_a_variant_is_the_original(): void
    {
        Cabinet::transformer(null);
        $photo = Folder::at('inbox')->addBytes('a.png', self::png(8, 8));
        $this->assertSame("/cabinet/entries/{$photo->id}/content", $photo->url(Variant::Thumb));
        $this->get("/cabinet/entries/{$photo->id}/variants/thumb")->assertRedirect("/cabinet/entries/{$photo->id}/content");
    }

    #[Test]
    public function apps_can_register_the_routes_themselves(): void
    {
        \Illuminate\Support\Facades\Route::middleware('web')->group(fn () => Cabinet::routes('/files'));
        Folder::at('inbox')->addBytes('a.txt', 'a');
        $this->getJson('/files/folders?path=inbox')->assertOk()->assertJsonPath('entries.0.name', 'a.txt');
    }

    #[Test]
    public function without_routes_urls_are_temporary_urls_of_the_disk(): void
    {
        config(['cabinet.routes' => false]);
        $entry = Folder::at('inbox')->addBytes('a.pdf', self::PDF);
        $this->assertStringContainsString("cabinet/{$entry->id}/original.pdf", $entry->originalUrl());
        $this->assertStringNotContainsString('/cabinet/entries/', $entry->originalUrl());
    }
}
