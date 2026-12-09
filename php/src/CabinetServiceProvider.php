<?php

namespace Cabinet;

use Cabinet\Exceptions\Misconfigured;
use Cabinet\Transformers\Cloudflare;
use Cabinet\Transformers\Imgproxy;
use Cabinet\Transformers\Native;
use Cabinet\Transformers\Transformer;
use Illuminate\Console\Scheduling\Schedule;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Route;
use Illuminate\Support\ServiceProvider;
use Throwable;

/**
 * Registers cabinet: its configuration, its migration, its commands, its HTTP API, and what
 * `config/cabinet.php` declares. After the app has booted, it checks what was registered, and
 * the app does not start when something cannot work.
 */
final class CabinetServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->mergeConfigFrom(__DIR__.'/../config/cabinet.php', 'cabinet');
        $this->app->singleton(Cabinet::class);
    }

    public function boot(): void
    {
        $this->loadMigrationsFrom(__DIR__.'/../database/migrations');
        if ($this->app->runningInConsole()) {
            $this->publishes([__DIR__.'/../config/cabinet.php' => config_path('cabinet.php')], 'cabinet-config');
            $this->publishes([__DIR__.'/../database/migrations' => database_path('migrations')], 'cabinet-migrations');
            $this->commands([Console\MakeVariants::class, Console\Refresh::class, Console\Clean::class, Console\Sync::class, Console\Upgrade::class]);
            $this->app->booted(fn () => $this->schedule());
        }

        $this->declare($this->app->make(Cabinet::class));

        if (config('cabinet.routes')) {
            Route::middleware(config('cabinet.middleware', ['web']))
                ->prefix((string) config('cabinet.prefix', '/cabinet'))
                ->group(fn () => Http\Routes::register());
        }

        $this->app->booted(function () {
            if (! $this->app->runningInConsole() || $this->app->runningUnitTests()) {
                $this->check($this->app->make(Cabinet::class));
            }
        });
    }

    /** Registers the sync schedule: `CABINET_SYNC_MINUTES`, default 15. `0` turns it off. */
    private function schedule(): void
    {
        $minutes = (int) config('cabinet.sync_minutes', 15);
        if ($minutes <= 0) {
            return;
        }
        $expression = $minutes <= 59 ? "*/{$minutes} * * * *" : '0 * * * *';
        $this->app->make(Schedule::class)->command('cabinet:sync')->cron($expression);
    }

    /** Registers what `config/cabinet.php` declares. */
    private function declare(Cabinet $cabinet): void
    {
        foreach ((array) config('cabinet.sources', []) as $source) {
            $cabinet->source(is_string($source) ? $this->app->make($source) : $source);
        }
        foreach ((array) config('cabinet.connectors', []) as $connector) {
            $cabinet->connector(is_string($connector) ? $this->app->make($connector) : $connector);
        }
        $variants = config('cabinet.variants');
        if (is_string($variants)) {
            $cabinet->variants($variants);
        }
        foreach ((array) config('cabinet.models', []) as $model) {
            $cabinet->model($model);
        }
        foreach ((array) config('cabinet.fixed', []) as $base => $enum) {
            $cabinet->fixed($enum, is_string($base) ? $base : '');
        }
        $cabinet->transformer($this->transformer());
    }

    private function transformer(): ?Transformer
    {
        $transformer = config('cabinet.transformer');

        return match (true) {
            $transformer instanceof Transformer => $transformer,
            $transformer === 'native' => new Native,
            $transformer === 'imgproxy' => $this->imgproxy(),
            $transformer === 'cloudflare' => new Cloudflare((string) config('cabinet.cloudflare.zone')),
            is_string($transformer) && class_exists($transformer) => $this->app->make($transformer),
            default => null,
        };
    }

    private function imgproxy(): Imgproxy
    {
        $imgproxy = new Imgproxy((string) config('cabinet.imgproxy.url'));
        $key = config('cabinet.imgproxy.key');
        $salt = config('cabinet.imgproxy.salt');

        return is_string($key) && $key !== '' && is_string($salt) ? $imgproxy->signed($key, $salt) : $imgproxy;
    }

    /** The boot check: what was registered, the configuration, and the schema version. */
    public function check(Cabinet $cabinet): void
    {
        $problems = $cabinet->problems();
        $disk = (string) config('cabinet.disk');
        if (config("filesystems.disks.{$disk}") === null) {
            $problems[] = "the disk `{$disk}` (CABINET_DISK) is not configured";
        }
        $connection = config('cabinet.connection') ?: config('database.default');
        if ((string) config("database.connections.{$connection}.prefix", '') !== '') {
            $problems[] = "the database connection `{$connection}` (CABINET_CONNECTION) has a table prefix, and the cabinet tables have fixed names";
        }
        $prefix = (string) config('cabinet.prefix');
        if (config('cabinet.routes') && ! $cabinet->hasAuthorizer()) {
            $problems[] = 'the HTTP API is on, but no authorizer is registered: add `.authorize(...)` to the provider, or set CABINET_ROUTES=false';
        }
        if (config('cabinet.routes') && (! str_starts_with($prefix, '/') || strlen($prefix) < 2 || str_ends_with($prefix, '/'))) {
            $problems[] = "CABINET_PREFIX `{$prefix}` must start with `/`, have a name, and not end with `/`";
        }
        $version = self::schemaVersion();
        if ($version !== null && $version > Cabinet::SCHEMA_VERSION) {
            $problems[] = "the cabinet tables have the schema version {$version}, and this version of cabinet knows only ".Cabinet::SCHEMA_VERSION.'; update the package';
        }
        if ($problems !== []) {
            throw new Misconfigured($problems);
        }
    }

    /** The `schema_version` in `cabinet_meta`, or `null` before the migration. */
    public static function schemaVersion(): ?int
    {
        try {
            $value = DB::connection(config('cabinet.connection') ?: null)->table('cabinet_meta')->where('key', 'schema_version')->value('value');
        } catch (Throwable) {
            return null;
        }

        return is_numeric($value) ? (int) $value : null;
    }
}
