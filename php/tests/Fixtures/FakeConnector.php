<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Connectors\BaseConnector;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\ConnectorField;
use Cabinet\Connectors\RemoteChanges;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Connectors\RemotePage;
use Cabinet\Connectors\RemoteThumbnail;
use Cabinet\Connectors\SupportsChanges;
use Cabinet\Connectors\SupportsFeeds;
use Cabinet\Connectors\SupportsSearch;
use Cabinet\Connectors\SupportsThumbnails;
use Cabinet\Connectors\UsesFolderIds;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Support\Files;

/**
 * A connector for the tests: an in-memory tree of folders and files, a change feed, feeds and a
 * search. It navigates by folder ID, so the folder-ID cache of the mount listing is used.
 */
final class FakeConnector extends BaseConnector implements SupportsChanges, SupportsFeeds, SupportsSearch, SupportsThumbnails, UsesFolderIds
{
    /** @var array<string, RemoteItem> */
    public array $items = [];

    /** @var array<string, string> */
    public array $bytes = [];

    /** @var array<string, list<string>> */
    public array $feedItems = ['recent' => [], 'shared' => []];

    public ?RemoteChanges $changeFeed = null;

    /** A message that makes every call fail. */
    public ?string $failure = null;

    public bool $authenticationFailure = false;

    /** @var list<string> */
    public array $calls = [];

    public int $thumbnails = 0;

    public function name(): string
    {
        return 'fake';
    }

    public function label(): string
    {
        return 'Fake';
    }

    public function capabilities(): array
    {
        return [Capability::Thumbnails, Capability::Changes, Capability::Feeds, Capability::Search];
    }

    public function configFields(): array
    {
        return [ConnectorField::text('site', 'Site', true)];
    }

    public function credentialsFields(): array
    {
        return [ConnectorField::password('token', 'Token', true)];
    }

    public function addFolder(string $id, string $name, ?string $parent = null): self
    {
        $this->items[$id] = new RemoteItem(id: $id, parent: $parent, name: $name, folder: true);

        return $this;
    }

    public function addFile(string $id, string $name, string $bytes, ?string $parent = null, ?string $version = null, ?string $modified = null, ?string $mime = null): self
    {
        $mime ??= Files::mimeOfName($name) ?? 'application/octet-stream';
        $kind = Kind::ofFile($mime, $name);
        $this->items[$id] = new RemoteItem(
            id: $id,
            parent: $parent,
            name: $name,
            folder: false,
            kind: $kind,
            mime: $mime,
            size: strlen($bytes),
            version: $version ?? 'v1',
            modified: $modified ?? '2026-12-10T09:00:00Z',
            webUrl: "https://fake.example/{$id}",
        );
        $this->bytes[$id] = $bytes;

        return $this;
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        $this->guard();
        $this->calls[] = 'list:'.($folder ?? '');
        $items = array_values(array_filter($this->items, fn (RemoteItem $item) => $item->parent === $folder));
        usort($items, fn (RemoteItem $a, RemoteItem $b) => ($b->folder <=> $a->folder) ?: strcmp($a->name, $b->name));

        return new RemotePage($items);
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        $this->guard();
        $this->calls[] = "stat:{$id}";

        return $this->items[$id] ?? null;
    }

    public function read(Connection $connection, string $id)
    {
        $this->guard();
        $this->calls[] = "read:{$id}";
        if (! isset($this->bytes[$id])) {
            throw new RemoteFailed("no item `{$id}`", missing: true);
        }
        $stream = fopen('php://temp', 'w+b');
        fwrite($stream, $this->bytes[$id]);
        rewind($stream);

        return $stream;
    }

    public function thumbnail(Connection $connection, string $id, int $size): ?RemoteThumbnail
    {
        $this->guard();
        $this->thumbnails++;
        $this->calls[] = "thumbnail:{$id}:{$size}";

        return new RemoteThumbnail("\x89PNG\r\n\x1a\nfake", 'image/png');
    }

    public function changes(Connection $connection, ?string $cursor): RemoteChanges
    {
        $this->guard();
        $this->calls[] = 'changes:'.($cursor ?? '');

        return $this->changeFeed ?? new RemoteChanges(cursor: 'cursor-1');
    }

    public function feeds(): array
    {
        return ['recent' => 'Recent', 'shared' => 'Shared'];
    }

    public function feed(Connection $connection, string $name, ?string $cursor): RemotePage
    {
        $this->guard();
        $this->calls[] = "feed:{$name}";
        $items = array_values(array_filter(array_map(fn (string $id) => $this->items[$id] ?? null, $this->feedItems[$name] ?? [])));

        return new RemotePage($items);
    }

    public function search(Connection $connection, string $text, ?string $cursor): RemotePage
    {
        $this->guard();
        $this->calls[] = "search:{$text}";
        $needle = mb_strtolower($text);
        $items = array_values(array_filter($this->items, fn (RemoteItem $item) => ! $item->folder && str_contains(mb_strtolower($item->name), $needle)));

        return new RemotePage($items);
    }

    private function guard(): void
    {
        if ($this->failure !== null) {
            throw new RemoteFailed($this->failure, authentication: $this->authenticationFailure);
        }
    }
}
