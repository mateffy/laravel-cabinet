<?php

namespace Cabinet\Connectors;

use Cabinet\Exceptions\Misconfigured;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;

/**
 * Google Drive. The identity is the file ID, the version is `version`, the change feed is
 * `changes.list`, and the feeds are `@recent` and `@shared`. As the Rust reference
 * `src/connectors/google.rs`.
 */
final class Google extends CloudConnector implements SupportsChanges, SupportsFeeds, SupportsOauth, SupportsSearch, SupportsThumbnails, UsesFolderIds
{
    private const FOLDER_MIME = 'application/vnd.google-apps.folder';

    private const FIELDS = 'id,name,mimeType,size,version,modifiedTime,webViewLink,parents,trashed,sharedWithMeTime';

    public function name(): string
    {
        return 'google';
    }

    public function label(): string
    {
        return 'Google Drive';
    }

    public function capabilities(): array
    {
        return [Capability::Thumbnails, Capability::Changes, Capability::Feeds, Capability::Search, Capability::Oauth];
    }

    protected function baseUrl(): string
    {
        return 'https://www.googleapis.com/drive/v3';
    }

    protected function scope(): string
    {
        return 'https://www.googleapis.com/auth/drive.readonly';
    }

    protected function tokenUrl(): string
    {
        return 'https://oauth2.googleapis.com/token';
    }

    protected function tokenFields(): array
    {
        return [
            'client_id' => $this->clientId(),
            'client_secret' => $this->clientSecret(),
        ];
    }

    // Listing.

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        $url = $cursor ?? self::filesUrl("'".($folder ?? 'root')."' in parents and trashed=false");

        return $this->page($this->json($connection, $url));
    }
    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        try {
            $body = $this->json($connection, "/files/{$id}", ['fields' => self::FIELDS, 'supportsAllDrives' => 'true']);
        } catch (RemoteFailed $error) {
            if ($error->missing) {
                return null;
            }
            throw $error;
        }

        return isset($body['id']) ? $this->item($body) : null;
    }

    public function read(Connection $connection, string $id)
    {
        $body = $this->json($connection, "/files/{$id}", ['fields' => 'mimeType', 'supportsAllDrives' => 'true']);
        $mime = $body['mimeType'] ?? null;
        $export = is_string($mime) ? self::exportMime($mime) : null;
        if ($export !== null) {
            // A Google-native file has no bytes: export it, as the Rust crate does.
            return $this->get($connection, "/files/{$id}/export", ['mimeType' => $export])->toPsrResponse()->getBody()->detach();
        }

        return $this->get($connection, "/files/{$id}", ['alt' => 'media', 'supportsAllDrives' => 'true'])->toPsrResponse()->getBody()->detach();
    }

    public function thumbnail(Connection $connection, string $id, int $size): RemoteThumbnail
    {
        $size = max(16, min(2048, $size));
        $response = $this->get($connection, "/files/{$id}/thumbnail", ['sz' => "w{$size}"]);

        return new RemoteThumbnail($response->body(), $response->header('Content-Type') ?: 'image/jpeg');
    }

    // The change feed.

    public function changes(Connection $connection, ?string $cursor): RemoteChanges
    {
        if ($cursor === null) {
            $body = $this->json($connection, '/changes/startPageToken');
            $token = $body['startPageToken'] ?? null;
            if (! is_string($token)) {
                throw new RemoteFailed('Google Drive gave no start page token');
            }
            $cursor = $token;
        }
        $changed = [];
        $deleted = [];
        while (true) {
            $body = $this->json($connection, '/changes', [
                'pageToken' => $cursor,
                'pageSize' => 200,
                'fields' => 'changes(fileId,removed,file('.self::FIELDS.')),nextPageToken,newStartPageToken',
                'supportsAllDrives' => 'true',
            ]);
            foreach ($body['changes'] ?? [] as $change) {
                if (! is_array($change)) {
                    continue;
                }
                if (($change['removed'] ?? false) === true) {
                    $fileId = $change['fileId'] ?? null;
                    if (is_string($fileId) && $fileId !== '') {
                        $deleted[] = $fileId;
                    }
                    continue;
                }
                $file = $change['file'] ?? null;
                $item = is_array($file) ? $this->item($file) : null;
                if ($item !== null && ! $item->folder) {
                    $changed[] = $item;
                }
            }
            $next = $body['nextPageToken'] ?? null;
            if (is_string($next)) {
                $cursor = $next;
                continue;
            }
            $start = $body['newStartPageToken'] ?? null;
            if (is_string($start)) {
                $cursor = $start;
            }
            break;
        }

        return new RemoteChanges($changed, $deleted, $cursor);
    }

    // Feeds and search.

    public function feeds(): array
    {
        return ['recent' => 'Recent', 'shared' => 'Shared'];
    }

    public function feed(Connection $connection, string $name, ?string $cursor): RemotePage
    {
        $url = $cursor ?? match ($name) {
            'recent' => $this->baseUrl().'/files?q='.rawurlencode('trashed=false').'&orderBy='.rawurlencode('modifiedTime desc').'&pageSize=100&fields='.rawurlencode('files('.self::FIELDS.'),nextPageToken').'&supportsAllDrives=true',
            'shared' => $this->filesUrl('sharedWithMe=true and trashed=false'),
            default => throw new RemoteFailed("the google connector has no feed `{$name}`"),
        };

        return $this->page($this->json($connection, $url));
    }

    public function search(Connection $connection, string $text, ?string $cursor): RemotePage
    {
        $url = $cursor ?? $this->filesUrl("name contains '".str_replace("'", "\\'", $text)."' and trashed=false");

        return $this->page($this->json($connection, $url));
    }

    // OAuth.

    public function authorizeUrl(string $state, string $redirectUri): string
    {
        return 'https://accounts.google.com/o/oauth2/v2/auth?'.http_build_query([
            'client_id' => $this->clientId(),
            'redirect_uri' => $redirectUri,
            'response_type' => 'code',
            'scope' => $this->scope(),
            'access_type' => 'offline',
            'prompt' => 'consent',
            'state' => $state,
        ]);
    }

    public function exchange(string $code, string $redirectUri): array
    {
        return $this->requestToken([
            'grant_type' => 'authorization_code',
            'code' => $code,
            'redirect_uri' => $redirectUri,
            'scope' => $this->scope(),
        ]);
    }

    // The JSON of the provider.

    /** The URL of a files query, as the Rust reference builds it. */
    private function filesUrl(string $query): string
    {
        return $this->baseUrl().'/files?q='.rawurlencode($query).'&pageSize=200&fields='.rawurlencode('files('.self::FIELDS.'),nextPageToken').'&supportsAllDrives=true&includeItemsFromAllDrives=true';
    }

    /** @param  array<string, mixed>  $body */
    private function page(array $body): RemotePage
    {
        $items = [];
        foreach ($body['files'] ?? [] as $raw) {
            $item = is_array($raw) ? $this->item($raw) : null;
            if ($item !== null) {
                $items[] = $item;
            }
        }
        $next = $body['nextPageToken'] ?? null;

        return new RemotePage($items, is_string($next) ? $this->baseUrl().'/files?pageToken='.rawurlencode($next).'&pageSize=200&fields='.rawurlencode('files('.self::FIELDS.'),nextPageToken').'&supportsAllDrives=true&includeItemsFromAllDrives=true' : null);
    }

    /** @param  array<string, mixed>  $raw */
    private function item(array $raw): ?RemoteItem
    {
        $id = $raw['id'] ?? null;
        if (! is_string($id) || $id === '') {
            return null;
        }
        $mime = $raw['mimeType'] ?? null;
        $folder = $mime === self::FOLDER_MIME;
        // A Google-native file is served as its export, so the item reports that form, as the Rust
        // crate does. The kind comes from the form that has the bytes.
        if (! $folder && is_string($mime)) {
            $mime = self::exportMime($mime) ?? $mime;
        }
        $name = (string) ($raw['name'] ?? '');
        $parents = $raw['parents'] ?? null;
        $listed = is_array($parents) && is_string($parents[0] ?? null) ? $parents[0] : null;
        $size = $raw['size'] ?? null;

        return new RemoteItem(
            id: $id,
            parent: $listed,
            name: $name,
            folder: $folder,
            kind: $folder ? Kind::Other : Kind::ofFile(is_string($mime) ? $mime : '', $name),
            mime: is_string($mime) ? $mime : null,
            size: $folder || ! is_numeric($size) ? null : (int) $size,
            version: is_string($raw['version'] ?? null) ? $raw['version'] : null,
            modified: is_string($raw['modifiedTime'] ?? null) ? $raw['modifiedTime'] : null,
            webUrl: is_string($raw['webViewLink'] ?? null) ? $raw['webViewLink'] : null,
        );
    }

    /** The form that a Google-native file is served in, or `null` for a file with its own bytes. */
    private static function exportMime(string $mime): ?string
    {
        return match (true) {
            $mime === 'application/vnd.google-apps.drawing' => 'image/png',
            str_starts_with($mime, 'application/vnd.google-apps.') => 'application/pdf',
            default => null,
        };
    }

    private function clientId(): string
    {
        $clientId = config('cabinet.google.client_id');
        if (! is_string($clientId) || $clientId === '') {
            throw new Misconfigured(['CABINET_GOOGLE_CLIENT_ID is not set, and the `google` connector needs it']);
        }

        return $clientId;
    }

    private function clientSecret(): string
    {
        $secret = config('cabinet.google.client_secret');

        return is_string($secret) ? $secret : '';
    }
}
