<?php

namespace Cabinet\Connectors;

use Cabinet\Exceptions\Misconfigured;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Illuminate\Http\Client\Response;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;

/**
 * Dropbox. The identity is the file ID (`id:…`), the version is `rev`, the change feed is
 * `list_folder/continue`, and thumbnails come from `get_thumbnail_v2`. As the Rust reference
 * `src/connectors/dropbox.rs`.
 */
final class Dropbox extends CloudConnector implements SupportsChanges, SupportsOauth, SupportsThumbnails
{
    public function name(): string
    {
        return 'dropbox';
    }

    public function label(): string
    {
        return 'Dropbox';
    }

    public function capabilities(): array
    {
        return [Capability::Thumbnails, Capability::Changes, Capability::Oauth];
    }

    protected function baseUrl(): string
    {
        return 'https://api.dropboxapi.com/2';
    }

    protected function tokenUrl(): string
    {
        return 'https://api.dropboxapi.com/oauth2/token';
    }

    protected function tokenHeaders(): array
    {
        return ['Authorization' => 'Basic '.base64_encode($this->key().':'.$this->secret())];
    }

    // Listing.

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        $body = $cursor === null
            ? $this->post($connection, '/files/list_folder', [
                'path' => self::path($folder),
                'recursive' => false,
                'include_deleted' => true,
                'limit' => 200,
            ])
            : $this->post($connection, '/files/list_folder/continue', ['cursor' => $cursor]);
        $this->rememberPaths($connection, $body);

        return $this->page($body);
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        // A 409 is Dropbox's answer for a path that is gone: it is not a failure of the connection,
        // so the request goes out without the failure handling of `postJson()`.
        $response = $this->request($connection)
            ->post('/files/get_metadata', ['path' => $id]);
        if ($response->status() === 409 && str_contains($this->errorText($response), 'not_found')) {
            return null;
        }
        if ($response->failed()) {
            $this->fail($connection, $response);
        }
        $body = $response->json();

        return is_array($body) && isset($body['id']) ? $this->item($body) : null;
    }

    public function read(Connection $connection, string $id)
    {
        return $this->content($connection, '/files/download', ['path' => $id])->toPsrResponse()->getBody()->detach();
    }

    public function thumbnail(Connection $connection, string $id, int $size): RemoteThumbnail
    {
        $size = match (true) {
            $size <= 32 => 'w32h32',
            $size <= 64 => 'w64h64',
            $size <= 128 => 'w128h128',
            $size <= 256 => 'w256h256',
            $size <= 480 => 'w480h320',
            $size <= 640 => 'w640h480',
            $size <= 960 => 'w960h640',
            default => 'w1024h768',
        };
        $response = $this->content($connection, '/files/get_thumbnail_v2', [
            'resource' => ['.tag' => 'path', 'path' => $id],
            'format' => ['.tag' => 'jpeg'],
            'size' => ['.tag' => $size],
        ]);

        return new RemoteThumbnail($response->body(), $response->header('Content-Type') ?: 'image/jpeg');
    }

    // The change feed.

    public function changes(Connection $connection, ?string $cursor): RemoteChanges
    {
        $body = $cursor === null
            // The first sync starts at the root: everything cabinet does not have yet is new.
            ? $this->post($connection, '/files/list_folder', [
                'path' => '',
                'recursive' => true,
                'include_deleted' => true,
                'limit' => 500,
            ])
            : $this->post($connection, '/files/list_folder/continue', ['cursor' => $cursor]);
        $changed = [];
        $deleted = [];
        foreach ($body['entries'] ?? [] as $raw) {
            if (! is_array($raw)) {
                continue;
            }
            $tag = $raw['.tag'] ?? null;
            if ($tag === 'deleted') {
                $path = $raw['path_lower'] ?? null;
                $id = is_string($path) ? $this->recallPath($connection, $path) : null;
                if ($id !== null) {
                    $deleted[] = $id;
                }
                continue;
            }
            if ($tag === 'folder') {
                continue;
            }
            $item = $this->item($raw);
            if ($item !== null) {
                $changed[] = $item;
            }
        }
        $next = $body['cursor'] ?? null;

        return new RemoteChanges($changed, $deleted, is_string($next) ? $next : null);
    }

    // OAuth.

    public function authorizeUrl(string $state, string $redirectUri): string
    {
        return 'https://www.dropbox.com/oauth2/authorize?'.http_build_query([
            'client_id' => $this->key(),
            'response_type' => 'code',
            'token_access_type' => 'offline',
            'redirect_uri' => $redirectUri,
            'state' => $state,
        ]);
    }

    public function exchange(string $code, string $redirectUri): array
    {
        return $this->requestToken([
            'grant_type' => 'authorization_code',
            'code' => $code,
            'redirect_uri' => $redirectUri,
        ]);
    }

    // The JSON of the provider.

    /** @param  array<string, mixed>  $body */
    private function page(array $body): RemotePage
    {
        $items = [];
        foreach ($body['entries'] ?? [] as $raw) {
            if (! is_array($raw)) {
                continue;
            }
            $item = $this->item($raw);
            if ($item !== null) {
                $items[] = $item;
            }
        }
        $hasMore = (bool) ($body['has_more'] ?? false);
        $cursor = $body['cursor'] ?? null;

        return new RemotePage($items, $hasMore && is_string($cursor) ? $cursor : null);
    }

    /** @param  array<string, mixed>  $entry */
    private function item(array $entry): ?RemoteItem
    {
        $id = $entry['id'] ?? null;
        if (! is_string($id) || $id === '') {
            return null;
        }
        $name = (string) ($entry['name'] ?? '');
        $path = (string) ($entry['path_lower'] ?? '');
        $folder = ($entry['.tag'] ?? null) === 'folder';
        $modified = $entry['server_modified'] ?? $entry['client_modified'] ?? null;
        $display = $entry['path_display'] ?? null;

        return new RemoteItem(
            id: $id,
            parent: self::parentOf($path),
            name: $name,
            folder: $folder,
            kind: $folder ? Kind::Other : Kind::ofExtension(self::extension($name)),
            mime: null,
            size: ! $folder && isset($entry['size']) && is_numeric($entry['size']) ? (int) $entry['size'] : null,
            version: is_string($entry['rev'] ?? null) ? $entry['rev'] : null,
            modified: is_string($modified) ? $modified : null,
            webUrl: is_string($display) ? 'https://www.dropbox.com/home'.implode('/', array_map('rawurlencode', explode('/', $display))) : null,
        );
    }

    /** The Dropbox path of a folder, with a leading slash. */
    private static function path(?string $folder): string
    {
        return $folder === null || trim($folder, '/') === '' ? '' : '/'.trim($folder, '/');
    }

    private static function parentOf(string $path): ?string
    {
        $slash = strrpos($path, '/');

        return $slash === false || $slash === 0 ? null : substr($path, 0, $slash);
    }

    private static function extension(string $name): string
    {
        $dot = strrpos($name, '.');

        return $dot === false ? '' : substr($name, $dot + 1);
    }

    /** Dropbox speaks paths as well as IDs, so a deleted item's path finds the entry that had it. */
    private function rememberPaths(Connection $connection, array $body): void
    {
        foreach ($body['entries'] ?? [] as $entry) {
            $path = is_array($entry) ? ($entry['path_lower'] ?? null) : null;
            $id = is_array($entry) ? ($entry['id'] ?? null) : null;
            if (is_string($path) && is_string($id)) {
                Cache::put(self::pathKey($connection, $path), $id, 86400);
            }
        }
    }

    private function recallPath(Connection $connection, string $path): ?string
    {
        $id = Cache::get(self::pathKey($connection, $path));

        return is_string($id) ? $id : null;
    }

    private static function pathKey(Connection $connection, string $path): string
    {
        return "cabinet:connections:{$connection->id}:dropbox:{$path}";
    }

    /** A request to a content endpoint, with the Dropbox API argument header. */
    private function content(Connection $connection, string $path, array $argument): Response
    {
        $response = Http::withToken($this->token($connection))
            ->withHeaders(['Dropbox-API-Arg' => json_encode($argument, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)])
            ->timeout(60)
            ->post("https://content.dropboxapi.com/2{$path}");
        if ($response->failed()) {
            $this->fail($connection, $response);
        }

        return $response;
    }

    private function key(): string
    {
        $key = config('cabinet.dropbox.key');
        if (! is_string($key) || $key === '') {
            throw new Misconfigured(['CABINET_DROPBOX_KEY is not set, and the `dropbox` connector needs it']);
        }

        return $key;
    }

    private function secret(): string
    {
        $secret = config('cabinet.dropbox.secret');

        return is_string($secret) ? $secret : '';
    }
}
