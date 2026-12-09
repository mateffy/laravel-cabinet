<?php

namespace Cabinet\Tests;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Queue;
use Illuminate\Support\Facades\Storage;
use Orchestra\Testbench\TestCase;

/**
 * The fixture app of the API conformance tests (`spec/conformance/api/*.json`): the app of
 * {@see ConformanceApp}, on the in-memory test database, with a fresh disk and queue per test.
 */
abstract class ConformanceCase extends TestCase
{
    use ConformanceApp;
    use RefreshDatabase;

    protected function defineEnvironment($app): void
    {
        $app['config']->set('database.default', 'testing');
        $app['config']->set('filesystems.disks.local', ['driver' => 'local', 'root' => storage_path('app/conformance')]);
        $this->defineConformance($app);
    }

    protected function defineDatabaseMigrations(): void
    {
        $this->loadMigrationsFrom(__DIR__.'/Fixtures/migrations');
    }

    protected function setUp(): void
    {
        parent::setUp();
        Storage::fake('local');
        Queue::fake();
        $this->seedContacts();
    }
}
