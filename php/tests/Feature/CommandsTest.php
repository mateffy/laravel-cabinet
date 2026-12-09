<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Folder;
use Cabinet\Models\Reference;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Contract;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\ListingRef;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class CommandsTest extends TestCase
{
    #[Test]
    public function variants_are_made_ahead_of_the_first_request(): void
    {
        $photo = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(120, 60));
        Folder::at('inbox')->addBytes('notes.txt', 'x');
        $this->artisan('cabinet:variants')->expectsOutputToContain('3 variants are ready.')->assertSuccessful();
        $this->assertSame(['card', 'thumb', 'wide'], array_keys($this->fresh($photo)->variants));
        Storage::disk('local')->assertExists("cabinet/{$photo->id}/wide.png");

        $this->artisan('cabinet:variants', ['--variant' => 'thumb', '--fresh' => true])->expectsOutputToContain('1 variants are ready.');
        $this->assertSame(['thumb'], array_keys($this->fresh($photo)->variants));
        Storage::disk('local')->assertMissing("cabinet/{$photo->id}/wide.png");
    }

    #[Test]
    public function variants_by_url_need_nothing_made(): void
    {
        \Cabinet\Facades\Cabinet::transformer(new \Cabinet\Transformers\Cloudflare('https://example.com'));
        $this->artisan('cabinet:variants')->expectsOutputToContain('there is nothing to make in the app')->assertSuccessful();
    }

    #[Test]
    public function refresh_asks_sources_again_and_updates_records(): void
    {
        Http::fake(['www.youtube.com/oembed*' => Http::sequence()->push(['title' => 'Old'])->push(['title' => 'New title'])]);
        $video = $this->acme()->files(ContactFolder::Videos)->addUrl('https://youtu.be/dQw4w9WgXcQ');
        $contract = Contract::query()->create();
        $record = Folder::at('inbox')->addRecord($contract);
        Folder::at('inbox')->addBytes('a.txt', 'a');
        $this->artisan('cabinet:refresh')->expectsOutputToContain('2 entries are up to date.')->assertSuccessful();
        $this->assertSame('New title', $this->fresh($video)->info()->title);
        $this->assertSame('Old', $this->fresh($video)->name);
        $this->assertSame(['title' => 'Contract #1', 'url' => '/contracts/1'], $this->fresh($record)->metadata['info']);
    }

    #[Test]
    public function clean_removes_the_references_of_models_that_are_gone(): void
    {
        $photo = Folder::at('photos')->addBytes('a.png', self::png(4, 4));
        $kept = Listing::query()->create(['title' => 'Kept']);
        $gone = Listing::query()->create(['title' => 'Gone']);
        $kept->references(ListingRef::Gallery)->attach($photo);
        $gone->references(ListingRef::Gallery)->attach($photo);
        Listing::query()->whereKey($gone->id)->delete();

        $this->artisan('cabinet:clean', ['--dry-run' => true])
            ->expectsOutput("listing {$gone->id}")
            ->expectsOutputToContain('1 models that no longer exist would lose their references.');
        $this->assertSame(2, Reference::query()->count());
        $this->artisan('cabinet:clean')->expectsOutputToContain('1 models that no longer exist lost their references.');
        $this->assertSame([(string) $kept->id], Reference::query()->pluck('model_key')->all());
    }
}
