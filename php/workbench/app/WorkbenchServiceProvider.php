<?php

namespace Workbench\App;

use Cabinet\Action;
use Cabinet\Facades\Cabinet as CabinetFacade;
use Cabinet\Target;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Foundation\Http\Middleware\PreventRequestForgery;
use Illuminate\Support\ServiceProvider;

/**
 * Wires the end-to-end app: one `Contact` at the fixed folders `contacts/{id}`, its morph alias,
 * the local disk of the run, and an authorizer that refuses the folder path `forbidden`.
 *
 * The database file and the storage root come from the environment that `php/tests/e2e/run.sh`
 * sets: `CABINET_E2E_DATABASE` and `CABINET_E2E_STORAGE`.
 */
final class WorkbenchServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $app = $this->app;

        $app['config']->set('database.default', 'sqlite');
        $app['config']->set('database.connections.sqlite', [
            'driver' => 'sqlite',
            'database' => self::env('CABINET_E2E_DATABASE'),
            'prefix' => '',
            'foreign_key_constraints' => true,
        ]);
        $app['config']->set('filesystems.disks.cabinet-e2e', [
            'driver' => 'local',
            'root' => self::env('CABINET_E2E_STORAGE'),
            'serve' => false,
            'throw' => true,
            'report' => false,
        ]);
        $app['config']->set('cabinet.disk', 'cabinet-e2e');
        $app['config']->set('cabinet.models', [Contact::class]);
        $app['config']->set('cabinet.variants', Variant::class);
    }

    public function boot(): void
    {
        Relation::enforceMorphMap(['contact' => Contact::class]);

        CabinetFacade::authorize(fn ($user, Action $action, Target $target) => ($target->folder->segments()[0] ?? null) !== 'forbidden');

        // The fixture's own routes: `workbench_path()` is the package root, so testbench cannot
        // discover routes under `php/workbench`. One group of four routes is less machinery than a
        // root-level workbench folder that exists only for this.
        $this->app->make('router')->middleware('web')->group(__DIR__.'/../routes/web.php');

        // `curl` has no session and no CSRF token; the fixture app is stateless. Laravel 13
        // renamed the middleware to `PreventRequestForgery`, and `ValidateCsrfToken` is a
        // deprecated subclass of it.
        $this->app->make('router')->removeMiddlewareFromGroup('web', PreventRequestForgery::class);
        $this->app->make('router')->removeMiddlewareFromGroup('web', \Illuminate\Foundation\Http\Middleware\ValidateCsrfToken::class);
    }

    private static function env(string $name): string
    {
        $value = getenv($name) ?: ($_ENV[$name] ?? ($_SERVER[$name] ?? null));
        if (! is_string($value) || $value === '') {
            throw new \RuntimeException("set {$name}: run php/tests/e2e/run.sh");
        }

        return $value;
    }
}
