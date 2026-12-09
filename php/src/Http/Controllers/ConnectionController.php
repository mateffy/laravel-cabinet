<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Cabinet;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\Connector;
use Cabinet\Connectors\Credentials;
use Cabinet\Connectors\HasFields;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\SupportsOauth;
use Cabinet\Connectors\SyncPolicy;
use Cabinet\Events\ConnectionCreated;
use Cabinet\Events\ConnectionDeleted;
use Cabinet\Exceptions\Conflict;
use Cabinet\Exceptions\ConnectionNotFound;
use Cabinet\Exceptions\Forbidden;
use Cabinet\Exceptions\Rejected;
use Cabinet\Exceptions\UnknownConnector;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Jobs\SyncConnection;
use Cabinet\Models\Connection;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\RedirectResponse;
use Illuminate\Http\Request;
use Illuminate\Http\Response;
use Illuminate\Support\Facades\URL;
use Illuminate\Validation\ValidationException;

/** Listing, connecting, changing and removing connections. */
final class ConnectionController
{
    /** `GET /connections`: the connections, without their credentials. */
    public function index(Request $request): JsonResponse
    {
        Access::check($request->user(), Action::Manage, FolderPath::root());

        return Respond::json(Connection::query()->orderBy('mount')->get()->map(fn (Connection $connection) => $connection->data())->all());
    }

    /** `POST /connections`: stores a connection of a connector that does not use OAuth. */
    public function store(Request $request): JsonResponse
    {
        $input = $request->validate([
            'connector' => ['required', 'string'],
            'name' => ['required', 'string', 'max:255'],
            'mount' => ['required', 'string'],
            'config' => ['nullable', 'array'],
            'credentials' => ['nullable', 'array'],
            'rules' => ['nullable', 'array'],
            'policy' => ['nullable', 'array'],
        ]);
        $connector = app(Cabinet::class)->connectors()[$input['connector']] ?? throw new UnknownConnector($input['connector']);
        $mount = self::freeMount($input['mount']);
        Access::check($request->user(), Action::Manage, $mount);
        $config = (array) ($input['config'] ?? []);
        $credentials = (array) ($input['credentials'] ?? []);
        self::checkFields($connector, $config, $credentials);
        if (in_array(Capability::Oauth, $connector->capabilities(), true) && $credentials === []) {
            throw new Rejected("connect `{$connector->name()}` through `/connections/connect/{$connector->name()}`");
        }
        $connection = Connection::query()->create([
            'connector' => $connector->name(),
            'name' => $input['name'],
            'mount' => $mount->value(),
            'config' => $config,
            'credentials' => $credentials === [] ? null : Credentials::encrypt($credentials),
            'rules' => $input['rules'] ?? null,
            'policy' => SyncPolicy::fromArray($input['policy'] ?? null)->toArray(),
            'state' => 'active',
        ]);
        event(new ConnectionCreated($connection));

        return Respond::json($connection->data(), 201);
    }

    /** `PATCH /connections/{id}`: renames, changes the rules or the policy of a connection. */
    public function update(Request $request, string $id): JsonResponse
    {
        $connection = self::find($id);
        Access::check($request->user(), Action::Manage, $connection->mountPath(), connection: $connection);
        $input = $request->validate([
            'name' => ['nullable', 'string', 'max:255'],
            'rules' => ['nullable', 'array'],
            'policy' => ['nullable', 'array'],
        ]);
        if (isset($input['name'])) {
            $connection->name = $input['name'];
        }
        if (array_key_exists('rules', $input)) {
            $connection->rules = $input['rules'];
        }
        if (array_key_exists('policy', $input)) {
            $connection->policy = SyncPolicy::fromArray($input['policy'])->toArray();
        }
        $connection->save();

        return Respond::json($connection->data());
    }

    /** `DELETE /connections/{id}`: removes a connection, and detaches or deletes its entries. */
    public function destroy(Request $request, string $id): Response
    {
        $connection = self::find($id);
        Access::check($request->user(), Action::Manage, $connection->mountPath(), connection: $connection);
        $input = $request->validate(['delete_entries' => ['nullable', 'boolean']]);
        $remote = app(Remote::class);
        foreach ($connection->entries()->orderBy('id')->get() as $entry) {
            if ($input['delete_entries'] ?? false) {
                $entry->delete();
                continue;
            }
            $remote->detach($entry);
        }
        $connection->delete();
        event(new ConnectionDeleted($connection));

        return response()->noContent();
    }

    /** `POST /connections/{id}/sync`: syncs one connection now. */
    public function sync(Request $request, string $id): JsonResponse
    {
        $connection = self::find($id);
        Access::check($request->user(), Action::Manage, $connection->mountPath(), connection: $connection);
        SyncConnection::dispatch($connection);

        return Respond::json(null, 202);
    }

    /** `GET /connections/connect/{connector}`: sends the browser to the provider. */
    public function connect(Request $request, string $connector): RedirectResponse
    {
        $connector = self::oauthConnector($connector);
        $mount = $request->query('mount');
        if (! is_string($mount) || trim($mount) === '') {
            throw new Rejected('give the connection a mount');
        }
        $mount = self::freeMount($mount);
        Access::check($request->user(), Action::Manage, $mount);
        $name = $request->query('name');
        $name = is_string($name) && trim($name) !== '' ? trim($name) : self::label($connector);
        $state = URL::temporarySignedRoute('cabinet.connections.callback', now()->addMinutes(10), [
            'connector' => $connector->name(),
            'name' => $name,
            'mount' => $mount->value(),
        ]);
        $redirect = route('cabinet.connections.callback', ['connector' => $connector->name()]);

        return redirect()->away($connector->authorizeUrl($state, $redirect));
    }

    /** `GET /connections/callback/{connector}`: stores the connection of the account that signed in. */
    public function callback(Request $request, string $connector): RedirectResponse
    {
        $connector = self::oauthConnector($connector);
        $error = $request->query('error');
        if (is_string($error) && $error !== '') {
            $description = $request->query('error_description');
            throw new Rejected('the provider refused: '.(is_string($description) && $description !== '' ? $description : $error));
        }
        $state = $request->query('state');
        if (! is_string($state) || $state === '') {
            throw new Rejected('the callback has no state');
        }
        $stateRequest = Request::create($state);
        if (! URL::hasValidSignature($stateRequest)) {
            throw new Forbidden;
        }
        if (! str_ends_with((string) parse_url($state, PHP_URL_PATH), "/connections/callback/{$connector->name()}")) {
            throw new Rejected('the callback is for another connector');
        }
        $code = $request->query('code');
        if (! is_string($code) || $code === '') {
            throw new Rejected('the callback has no code');
        }
        $mount = FolderPath::parse((string) $stateRequest->query('mount'));
        $mount->writable();
        if (Connection::query()->where('mount', $mount->value())->exists()) {
            throw new Conflict("a connection is at `{$mount->value()}` already");
        }
        $credentials = $connector->exchange($code, route('cabinet.connections.callback', ['connector' => $connector->name()]));
        $connection = Connection::query()->create([
            'connector' => $connector->name(),
            'name' => (string) $stateRequest->query('name'),
            'mount' => $mount->value(),
            'config' => [],
            'credentials' => Credentials::encrypt($credentials),
            'policy' => SyncPolicy::default()->toArray(),
            'state' => 'active',
        ]);
        event(new ConnectionCreated($connection));

        return redirect()->away((string) config('cabinet.connected_url', '/'));
    }

    private static function find(string $id): Connection
    {
        return Connection::query()->find($id) ?? throw new ConnectionNotFound($id);
    }

    /** The label that the browser shows for a connector. */
    private static function label(Connector $connector): string
    {
        return ConnectorController::info($connector)['label'];
    }

    private static function oauthConnector(string $name): Connector&SupportsOauth
    {
        $connector = app(Cabinet::class)->connectors()[$name] ?? throw new UnknownConnector($name);
        if (! $connector instanceof SupportsOauth) {
            throw new Rejected("the connector `{$name}` does not use OAuth");
        }

        return $connector;
    }

    /** The mount of a new connection: a writable path that no other connection uses. */
    private static function freeMount(string $mount): FolderPath
    {
        $path = FolderPath::parse($mount);
        $path->writable();
        if (Connection::query()->where('mount', $path->value())->exists()) {
            throw new Conflict("a connection is at `{$path->value()}` already");
        }

        return $path;
    }

    /** Checks the required fields of a connector, with the error keys of section 13.2. */
    private static function checkFields(Connector $connector, array $config, array $credentials): void
    {
        if (! $connector instanceof HasFields) {
            return;
        }
        $errors = [];
        foreach ($connector->configFields() as $field) {
            if ($field->required && self::missing($config[$field->name] ?? null)) {
                $errors["config.{$field->name}"][] = "{$field->label} is required";
            }
        }
        foreach ($connector->credentialsFields() as $field) {
            if ($field->required && self::missing($credentials[$field->name] ?? null)) {
                $errors["credentials.{$field->name}"][] = "{$field->label} is required";
            }
        }
        if ($errors !== []) {
            throw ValidationException::withMessages($errors);
        }
    }

    private static function missing(mixed $value): bool
    {
        return $value === null || $value === '';
    }
}
