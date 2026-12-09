<?php

namespace Cabinet\Connectors;

use Cabinet\Exceptions\Misconfigured;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Support\Json;
use Illuminate\Support\Facades\Http;

/**
 * Microsoft Graph: SharePoint, OneDrive and Teams. A mount root lists the drives of the account;
 * inside a drive the identity is `{drive id}:{item id}`, the version is the `cTag`, the change
 * feed is the delta query of each drive, and the feeds are `@recent` and `@shared`. As the Rust
 * reference `src/connectors/graph.rs`.
 */
final class Graph extends CloudConnector implements SupportsChanges, SupportsFeeds, SupportsOauth, SupportsSearch, SupportsThumbnails, UsesFolderIds
{
    private const BASE = 'https://graph.microsoft.com/v1.0';

    public function name(): string
    {
        return 'graph';
    }

    public function label(): string
    {
        return 'Microsoft 365';
    }

    public function capabilities(): array
    {
        return [Capability::Thumbnails, Capability::Changes, Capability::Feeds, Capability::Search, Capability::Oauth];
    }

    protected function baseUrl(): string
    {
        return self::BASE;
    }

    protected function scope(): string
    {
        return 'offline_access Files.Read.All Sites.Read.All';
    }

    protected function tokenUrl(): string
    {
        return "https://login.microsoftonline.com/{$this->tenant()}/oauth2/v2.0/token";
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
        if ($cursor !== null) {
            return $this->page($this->json($connection, $cursor), null, false);
        }
        if ($folder === null) {
            return $this->page($this->json($connection, '/me/drives'), null, true);
        }
        $colon = strpos($folder, ':');
        if ($colon === false) {
            // A drive of the account: its root children.
            return $this->page($this->json($connection, "/drives/{$folder}/root/children"), $folder, false);
        }
        [$drive, $item] = self::parseId($folder);

        return $this->page($this->json($connection, "/drives/{$drive}/items/{$item}/children"), $drive, false);
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        $colon = strpos($id, ':');
        if ($colon === false) {
            try {
                $body = $this->json($connection, "/drives/{$id}");
            } catch (RemoteFailed $error) {
                if ($error->missing) {
                    return null;
                }
                throw $error;
            }

            return $this->item($body, $id, true);
        }
        [$drive, $item] = self::parseId($id);
        try {
            $body = $this->json($connection, "/drives/{$drive}/items/{$item}");
        } catch (RemoteFailed $error) {
            if ($error->missing) {
                return null;
            }
            throw $error;
        }

        return $this->item($body, $drive, false);
    }

    public function read(Connection $connection, string $id)
    {
        if (! str_contains($id, ':')) {
            throw new RemoteFailed("`{$id}` is a drive, and a drive has no bytes");
        }
        [$drive, $item] = self::parseId($id);

        return $this->send($connection, 'GET', "/drives/{$drive}/items/{$item}/content")->toPsrResponse()->getBody()->detach();
    }

    public function thumbnail(Connection $connection, string $id, int $size): ?RemoteThumbnail
    {
        if (! str_contains($id, ':')) {
            return null;
        }
        [$drive, $item] = self::parseId($id);
        $size = $size <= 64 ? 'small' : ($size <= 120 ? 'medium' : 'large');
        $body = $this->json($connection, "/drives/{$drive}/items/{$item}/thumbnails/0/{$size}");
        $link = $body['url'] ?? null;
        if (! is_string($link) || $link === '') {
            return null;
        }
        // The thumbnail URL is pre-authorized and short-lived.
        $response = Http::timeout(30)->get($link);
        if ($response->failed()) {
            throw new RemoteFailed("Microsoft Graph answered {$response->status()} for a thumbnail");
        }

        return new RemoteThumbnail($response->body(), $response->header('Content-Type') ?: 'image/jpeg');
    }

    // The change feed.

    public function changes(Connection $connection, ?string $cursor): RemoteChanges
    {
        $decoded = $cursor === null ? null : json_decode($cursor, true);
        $drives = is_array($decoded) ? $decoded : $this->driveLinks($connection);
        $changed = [];
        $deleted = [];
        foreach ($drives as $index => $drive) {
            if (! is_array($drive) || ! is_string($drive['drive'] ?? null) || ! is_string($drive['link'] ?? null)) {
                continue;
            }
            $body = $this->delta($connection, $drive['link']);
            foreach ($body['value'] ?? [] as $raw) {
                if (! is_array($raw)) {
                    continue;
                }
                $item = $this->item($raw, $drive['drive'], false);
                if ($item === null) {
                    continue;
                }
                if (isset($raw['deleted'])) {
                    $deleted[] = $item->id;
                } elseif (isset($raw['file'])) {
                    $changed[] = $item;
                }
            }
            $link = $body['@odata.deltaLink'] ?? null;
            if (is_string($link)) {
                $drives[$index]['link'] = $link;
            }
        }

        return new RemoteChanges($changed, $deleted, Json::encode($drives));
    }

    /** Every drive of the account, at the start of its delta. */
    private function driveLinks(Connection $connection): array
    {
        $links = [];
        $url = '/me/drives';
        while ($url !== null) {
            $body = $this->json($connection, $url);
            foreach ($body['value'] ?? [] as $drive) {
                $id = is_array($drive) ? ($drive['id'] ?? null) : null;
                if (is_string($id) && $id !== '') {
                    $links[] = ['drive' => $id, 'link' => self::BASE."/drives/{$id}/root/delta"];
                }
            }
            $next = $body['@odata.nextLink'] ?? null;
            $url = is_string($next) ? $next : null;
        }

        return $links;
    }

    /** Reads a delta, following its pages, so the `@odata.deltaLink` is the answer. */
    private function delta(Connection $connection, string $link): array
    {
        $body = $this->json($connection, $link);
        $pages = 0;
        while (is_string($body['@odata.nextLink'] ?? null)) {
            if (++$pages > 100) {
                throw new RemoteFailed('the delta has too many pages');
            }
            $body = $this->json($connection, $body['@odata.nextLink']);
        }

        return $body;
    }

    // Feeds and search.

    public function feeds(): array
    {
        return ['recent' => 'Recent', 'shared' => 'Shared'];
    }

    public function feed(Connection $connection, string $name, ?string $cursor): RemotePage
    {
        $url = $cursor ?? match ($name) {
            'recent' => '/me/drive/recent',
            'shared' => '/me/drive/sharedWithMe',
            default => throw new RemoteFailed("the graph connector has no feed `{$name}`"),
        };

        return $this->page($this->json($connection, $url), null, false);
    }

    public function search(Connection $connection, string $text, ?string $cursor): RemotePage
    {
        $url = $cursor ?? "/me/drive/root/search(q='".rawurlencode($text)."')";

        return $this->page($this->json($connection, $url), null, false);
    }

    // OAuth.

    public function authorizeUrl(string $state, string $redirectUri): string
    {
        return "https://login.microsoftonline.com/{$this->tenant()}/oauth2/v2.0/authorize?".http_build_query([
            'client_id' => $this->clientId(),
            'response_type' => 'code',
            'redirect_uri' => $redirectUri,
            'response_mode' => 'query',
            'scope' => $this->scope(),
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

    /** @param  array<string, mixed>  $body */
    private function page(array $body, ?string $drive, bool $drives): RemotePage
    {
        $items = [];
        foreach ($body['value'] ?? [] as $raw) {
            if (! is_array($raw)) {
                continue;
            }
            $item = $this->item($raw, $drive, $drives);
            if ($item !== null) {
                $items[] = $item;
            }
        }
        $next = $body['@odata.nextLink'] ?? null;

        return new RemotePage($items, is_string($next) ? $next : null);
    }

    /** A Graph drive item, or a drive of the account. */
    private function item(array $raw, ?string $drive, bool $isDrive): ?RemoteItem
    {
        $remote = $raw['remoteItem'] ?? null;
        if (is_array($remote)) {
            $raw = $remote;
        }
        $id = $raw['id'] ?? null;
        if (! is_string($id) || $id === '') {
            return null;
        }
        $parentDrive = $raw['parentReference']['driveId'] ?? null;
        $drive = is_string($parentDrive) && $parentDrive !== '' ? $parentDrive : $drive;
        $id = $isDrive || $drive === null ? $id : "{$drive}:{$id}";
        $name = (string) ($raw['name'] ?? '');
        $folder = $isDrive || isset($raw['folder']);
        $mime = $raw['file']['mimeType'] ?? null;
        $parent = $raw['parentReference']['id'] ?? null;
        $size = $raw['size'] ?? null;

        return new RemoteItem(
            id: $id,
            parent: is_string($parent) && $parent !== '' ? ($drive === null ? $parent : "{$drive}:{$parent}") : null,
            name: $name,
            folder: $folder,
            kind: $folder ? Kind::Other : Kind::ofFile(is_string($mime) ? $mime : '', $name),
            mime: is_string($mime) ? $mime : null,
            size: $folder || ! is_numeric($size) ? null : (int) $size,
            version: is_string($raw['cTag'] ?? null) ? $raw['cTag'] : null,
            modified: is_string($raw['lastModifiedDateTime'] ?? null) ? $raw['lastModifiedDateTime'] : null,
            webUrl: is_string($raw['webUrl'] ?? null) ? $raw['webUrl'] : null,
        );
    }

    /**
     * The drive and the item of an ID. Every caller checks for the colon first, and `$id` is
     * `{drive}:{item}` or `me:{item}`; the empty string keeps the second part a string.
     *
     * @return array{0: string, 1: string}
     */
    private static function parseId(string $id): array
    {
        [$drive, $item] = explode(':', $id, 2) + [1 => ''];

        return [$drive, $item];
    }

    private function tenant(): string
    {
        $tenant = config('cabinet.graph.tenant');

        return is_string($tenant) && $tenant !== '' ? $tenant : 'common';
    }

    private function clientId(): string
    {
        $clientId = config('cabinet.graph.client_id');
        if (! is_string($clientId) || $clientId === '') {
            throw new Misconfigured(['CABINET_GRAPH_CLIENT_ID is not set, and the `graph` connector needs it']);
        }

        return $clientId;
    }

    private function clientSecret(): string
    {
        $secret = config('cabinet.graph.client_secret');

        return is_string($secret) ? $secret : '';
    }
}
