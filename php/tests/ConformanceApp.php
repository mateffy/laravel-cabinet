<?php

namespace Cabinet\Tests;

use Cabinet\Action;
use Cabinet\Actions\ActionInput;
use Cabinet\Actions\ActionResult;
use Cabinet\Actions\ServerAction;
use Cabinet\Cabinet;
use Cabinet\CabinetServiceProvider;
use Cabinet\Connectors\Dropbox;
use Cabinet\Connectors\Graph;
use Cabinet\Connectors\Google;
use Cabinet\Facades\Cabinet as CabinetFacade;
use Cabinet\Exceptions\Rejected;
use Cabinet\Models\Entry;
use Cabinet\Target;
use Cabinet\Tests\Conformance\Contact;
use Cabinet\Tests\Conformance\ContactVariant;
use Cabinet\Tests\Conformance\TestConnector;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Http\Request;

/**
 * The fixture app of the conformance tests (`spec/conformance/`): one `Contact` with the fixed
 * folders `photos` (images, one entry) and `documents`, the roles `cover`, `gallery` and
 * `contract`, an authorizer that allows everything but the folder `secret`, and a `test`
 * connector with a fixed remote tree. The same app as the Rust fixture
 * (`rust/tests/fixture/mod.rs`), so the same request means the same thing in both packages.
 *
 * The database, the disk and the test hooks (storage, queue) stay with the test case.
 */
trait ConformanceApp
{
    /** The app key of `spec/conformance/credentials.json`. */
    public const APP_KEY = 'base64:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=';

    protected function getPackageProviders($app): array
    {
        return [CabinetServiceProvider::class];
    }

    protected function getPackageAliases($app): array
    {
        return ['Cabinet' => CabinetFacade::class];
    }

    /** Everything of the fixture app but the database and the disk. */
    protected function defineConformance($app): void
    {
        $app['config']->set('app.key', self::APP_KEY);
        $app['config']->set('cache.default', 'array');
        $app['config']->set('cabinet.disk', 'local');
        $app['config']->set('cabinet.transformer', 'native');
        $app['config']->set('cabinet.variants', ContactVariant::class);
        $app['config']->set('cabinet.models', [Contact::class]);
        $app['config']->set('cabinet.connectors', [Graph::class, Google::class, Dropbox::class, TestConnector::class]);
        $app['config']->set('cabinet.graph.client_id', 'graph-client');
        $app['config']->set('cabinet.graph.client_secret', 'graph-secret');
        $app['config']->set('cabinet.dropbox.key', 'dropbox-key');
        $app['config']->set('cabinet.dropbox.secret', 'dropbox-secret');
        $app['config']->set('cabinet.google.client_id', 'google-client');
        $app['config']->set('cabinet.google.client_secret', 'google-secret');
        Relation::enforceMorphMap(['contact' => Contact::class]);
        $app->booted(function () {
            // The fixture refuses `Run(forbidden)`, whatever the entry, and the folder `secret`.
            CabinetFacade::authorize(fn ($user, Action $action, Target $target) => ! ($action === Action::Run && $target->action === 'forbidden')
                && ($target->folder->segments()[0] ?? null) !== 'secret');
            CabinetFacade::action(ServerAction::make('shout', 'Shout')
                ->icon('megaphone')->many()
                ->input([ActionInput::text('note', 'Note')])
                ->handle(function ($entries, array $input) {
                    $note = trim((string) ($input['note'] ?? ''));
                    if ($note === '') {
                        throw new Rejected('give a note');
                    }

                    return ActionResult::make()->message("Shouted {$note}");
                }));
            CabinetFacade::action(ServerAction::make('forbidden', 'Forbidden')
                ->handle(fn () => ActionResult::make()->message('This never runs')));
        });
    }

    /** The routes for the reference tests: PHP and Rust have no HTTP API for references. */
    protected function defineRoutes($router): void
    {
        $router->post('/_test/references/attach', fn (Request $request) => $this->reference($request, 'attach'));
        $router->post('/_test/references/sync', fn (Request $request) => $this->reference($request, 'sync'));
        $router->post('/_test/references/detach', fn (Request $request) => $this->reference($request, 'detach'));
    }

    private function reference(Request $request, string $operation): \Illuminate\Http\Response
    {
        $input = $request->validate(['key' => ['required', 'string'], 'role' => ['required', 'string'], 'entries' => ['required', 'array']]);
        $contact = Contact::query()->findOrFail($input['key']);
        $role = $contact->references($input['role']);
        $ids = array_values($input['entries']);
        match ($operation) {
            'attach' => $role->attachFor($request, Entry::findOrFailById($ids[0])),
            'sync' => $role->syncFor($request, $ids),
            'detach' => $role->detach(Entry::findOrFailById($ids[0])),
        };

        return response()->noContent();
    }

    /** The two contacts of the fixture app, for the tests that list model folders. */
    protected function seedContacts(): void
    {
        Contact::query()->create(['id' => 1, 'name' => 'Acme Corp']);
        Contact::query()->create(['id' => 2, 'name' => 'Globex']);
    }
}
