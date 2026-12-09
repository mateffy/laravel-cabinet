<?php

namespace Cabinet\Tests;

use Cabinet\Action;
use Cabinet\CabinetServiceProvider;
use Cabinet\Facades\Cabinet;
use Cabinet\Models\Entry;
use Cabinet\Sources\Link;
use Cabinet\Sources\Scheme;
use Cabinet\Target;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\Contract;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\SharedFolder;
use Cabinet\Tests\Fixtures\Variant;
use Cabinet\Kind;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Storage;
use Orchestra\Testbench\TestCase as Testbench;

/**
 * The test app: contacts with fixed folders at `crm/contacts`, shared fixed folders, typed
 * variants, YouTube, links with a `spotify` scheme, contracts that can be placed in folders, and
 * listings with references. The authorizer allows everything but the folder `secret`.
 */
abstract class TestCase extends Testbench
{
    use RefreshDatabase;

    protected function getPackageProviders($app): array
    {
        return [CabinetServiceProvider::class];
    }

    protected function getPackageAliases($app): array
    {
        return ['Cabinet' => Cabinet::class];
    }

    protected function defineEnvironment($app): void
    {
        $app['config']->set('database.default', 'testing');
        $app['config']->set('cache.default', 'array');
        $app['config']->set('filesystems.disks.private', ['driver' => 'local', 'root' => storage_path('app/private-test')]);
        $app['config']->set('cabinet.variants', Variant::class);
        $app['config']->set('cabinet.models', [Contact::class, Contract::class, Listing::class]);
        $app['config']->set('cabinet.fixed', ['shared' => SharedFolder::class]);
        Relation::enforceMorphMap([
            'contact' => Contact::class,
            'contract' => Contract::class,
            'listing' => Listing::class,
        ]);
        $app->booted(function () {
            Cabinet::source(Link::make()->scheme(
                Scheme::make('spotify')->kind(Kind::Audio)->embed(function (string $uri) {
                    $parts = preg_split('/[:\/]/', $uri);

                    return 'https://open.spotify.com/embed/track/'.end($parts);
                }),
            ));
            Cabinet::authorize(fn ($user, Action $action, Target $target) => ($target->folder->segments()[0] ?? null) !== 'secret');
        });
    }

    protected function defineDatabaseMigrations(): void
    {
        $this->loadMigrationsFrom(__DIR__.'/Fixtures/migrations');
    }

    protected function setUp(): void
    {
        parent::setUp();
        Storage::fake('local');
        Storage::fake('private');
    }

    protected function acme(): Contact
    {
        return Contact::query()->firstOrCreate(['id' => 1], ['name' => 'Acme Corp']);
    }

    protected function globex(): Contact
    {
        return Contact::query()->firstOrCreate(['id' => 2], ['name' => 'Globex']);
    }

    /** A PNG of `width` × `height`. */
    protected static function png(int $width, int $height): string
    {
        $image = imagecreatetruecolor($width, $height);
        for ($x = 0; $x < $width; $x += 4) {
            imagefilledrectangle($image, $x, 0, min($x + 3, $width - 1), $height - 1, imagecolorallocate($image, ($x * 7) % 255, 90, 120));
        }
        ob_start();
        imagepng($image);

        return (string) ob_get_clean();
    }

    protected const PDF = "%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";

    protected function fresh(Entry $entry): Entry
    {
        return Entry::query()->findOrFail($entry->id);
    }
}
