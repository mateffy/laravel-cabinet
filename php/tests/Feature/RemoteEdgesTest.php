<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Capability;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\RemoteChanges;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Connectors\RemotePage;
use Cabinet\Connectors\RemoteThumbnail;
use Cabinet\Connectors\SupportsThumbnails;
use Cabinet\Exceptions\Conflict;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Queue;
use PHPUnit\Framework\Attributes\Test;

/**
 * The paths of the remote system that the ordinary remote tests do not reach. The connector here
 * supports thumbnails only: a listing on the mount root therefore filters its own page, and the
 * connector is never asked to search.
 */
final class RemoteEdgesTest extends TestCase
{
    use HasConnections;

    private function files(): PlainConnector
    {
        $connector = new PlainConnector;
        \Cabinet\Facades\Cabinet::connector($connector);

        return $connector;
    }

    private function plainConnection(string $mount = 'connections/plain'): Connection
    {
        return $this->connection($mount, 'plain');
    }

    #[Test]
    public function a_listing_of_a_connector_without_search_filters_its_own_page(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connector->addFolder('d1', 'Campaigns');
        $connection = $this->plainConnection();

        $listing = app(Remote::class)->listing($connection, $connection->mountPath(), null, 'front');
        $this->assertSame(['front.png'], array_map(fn (array $item) => $item['name'], $listing['remote']));
        $this->assertSame([], $listing['folders']);
        // The connector itself was asked only for the page, never to search.
        $this->assertSame(['list:null'], $connector->calls);

        $listing = app(Remote::class)->listing($connection, $connection->mountPath(), null, 'campaigns');
        $this->assertSame([], $listing['remote']);
        $this->assertSame(['Campaigns'], array_map(fn (array $folder) => $folder['name'], $listing['folders']));
    }

    #[Test]
    public function a_mount_and_the_folders_inside_it_are_mounts(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFolder('d1', 'Campaigns');
        $connection = $this->plainConnection();
        $mount = $connection->mountPath();

        $this->assertSame('mount', app(Remote::class)->kind($connection, $mount));
        $this->assertSame('mount', app(Remote::class)->kind($connection, $mount->child('Campaigns')));
    }

    #[Test]
    public function a_missing_folder_of_a_mount_is_a_folder_not_found(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connection = $this->plainConnection();
        $connector->failing = true;

        $this->expectException(FolderNotFound::class);
        app(Remote::class)->listing($connection, $connection->mountPath());
    }

    #[Test]
    public function a_connector_without_thumbnails_has_no_thumbnail(): void
    {
        Queue::fake();
        // A connector that does not implement {@see SupportsThumbnails} has none.
        \Cabinet\Facades\Cabinet::connector(new MinimalConnector);
        $connection = $this->connection('connections/plain', 'minimal');

        $this->assertNull(app(Remote::class)->thumbnail($connection, 'f1', 64));
    }

    #[Test]
    public function using_a_remote_item_twice_gives_the_entry_that_exists(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();

        $first = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        $second = app(Remote::class)->use($connection, 'f1');
        $this->assertSame($first->id, $second->entry->id);
        $this->assertSame([], $second->replaced);

        // The same file into a folder inside the mount gives that entry again.
        $connector->addFolder('d1', 'Campaigns');
        $again = app(Remote::class)->use($connection, 'f1', $connection->mountPath()->child('Campaigns'));
        $this->assertSame($first->id, $again->entry->id);
    }

    #[Test]
    public function using_a_remote_item_outside_the_mount_is_refused(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();

        $this->expectException(Rejected::class);
        $this->expectExceptionMessage("isn't inside the mount");
        app(Remote::class)->use($connection, 'f1', FolderPath::parse('archive'));
    }

    #[Test]
    public function using_a_remote_item_that_is_gone_is_refused(): void
    {
        Queue::fake();
        $this->files();
        $connection = $this->plainConnection();

        $this->expectException(Rejected::class);
        $this->expectExceptionMessage('no remote file `gone`');
        app(Remote::class)->use($connection, 'gone');
    }

    #[Test]
    public function using_a_remote_folder_is_refused(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFolder('d1', 'Campaigns');
        $connection = $this->plainConnection();

        $this->expectException(Rejected::class);
        $this->expectExceptionMessage('no remote file `d1`');
        app(Remote::class)->use($connection, 'd1');
    }

    #[Test]
    public function a_copy_of_an_entry_that_is_not_remote_does_nothing(): void
    {
        Queue::fake();
        $this->files();
        $entry = Folder::at('archive')->addBytes('notes.txt', 'notes');

        app(Remote::class)->copy($entry);
        $this->assertSame('notes.txt', $entry->fresh()->name);
        $this->assertNull($entry->fresh()->sync_state);
    }

    #[Test]
    public function a_copy_of_an_item_that_is_gone_marks_the_entry_missing(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        // The item left the remote system before the copy. The default policy keeps the entry.
        $connector->remove('f1');
        app(Remote::class)->copy($entry);
        $this->assertSame(1, Entry::query()->count());
        $this->assertSame('missing', $entry->fresh()->sync_state);
    }

    #[Test]
    public function a_copy_of_a_file_that_does_not_match_its_metadata_fails(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        // The metadata says six bytes, the bytes are another size.
        $connector->items['f1'] = new RemoteItem(id: 'f1', name: 'front.png', folder: false, kind: $connector->items['f1']->kind, mime: 'image/png', size: 6, version: 'v1');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('failed', $entry->sync_state);
        $this->assertStringContainsString('changed while copying', (string) $entry->metadata['error']['message']);
    }

    #[Test]
    public function a_copy_of_a_file_whose_bytes_are_another_kind_fails(): void
    {
        Queue::fake();
        $connector = $this->files();
        // The metadata says PNG, the bytes are a PDF.
        $connector->addFile('f2', 'front.png', self::PDF, null, null, null, 'image/png');
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f2');

        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('failed', $entry->sync_state);
        $this->assertStringContainsString('the remote file is pdf, not image', (string) $entry->metadata['error']['message']);
    }

    #[Test]
    public function a_copy_without_a_stream_records_the_error(): void
    {
        Queue::fake();
        $connector = new NoStreamConnector;
        \Cabinet\Facades\Cabinet::connector($connector);
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('failed', $entry->sync_state);
        $this->assertStringContainsString('did not give a stream', (string) $entry->metadata['error']['message']);
    }

    #[Test]
    public function a_copy_that_throws_another_error_is_reported_and_recorded(): void
    {
        Queue::fake();
        $connector = new ThrowingConnector;
        \Cabinet\Facades\Cabinet::connector($connector);
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('failed', $entry->sync_state);
        $this->assertSame('the bytes are unreadable', $entry->metadata['error']['message']);
    }

    #[Test]
    public function a_copy_to_cabinet_of_an_entry_that_cannot_be_read_is_a_conflict(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        $connector->failure = 'the remote system is away';

        $this->expectException(Conflict::class);
        $this->expectExceptionMessage('has no copy yet');
        app(Remote::class)->copyToCabinet($entry, FolderPath::parse('archive'));
    }

    #[Test]
    public function a_detach_of_an_entry_that_cannot_be_read_is_a_remote_failure(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        $connector->failure = 'the remote system is away';

        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('could not copy the remote file');
        app(Remote::class)->detach($entry);
    }

    #[Test]
    public function a_sync_with_the_delete_policy_removes_the_entry_of_an_item_that_is_gone(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $connection->forceFill(['policy' => ['on_change' => 'update', 'on_delete' => 'delete']])->save();
        $connector->remove('f1');
        $connector->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');

        app(Remote::class)->sync($connection);

        $this->assertSame(0, Entry::query()->count());
        // Without a change feed the sync reads each entry, so there is no cursor to store.
        $this->assertNull($connection->fresh()->cursor);
    }

    #[Test]
    public function a_sync_keeps_an_entry_when_the_policy_says_keep(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->plainConnection();
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $connector->remove('f1');
        $connection->forceFill(['policy' => ['on_change' => 'update', 'on_delete' => 'keep']])->save();
        $connector->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');

        app(Remote::class)->sync($connection);

        $this->assertSame(1, Entry::query()->count());
        $this->assertSame('missing', $entry->fresh()->sync_state);
    }

    #[Test]
    public function a_folder_walk_is_asked_once_for_each_segment(): void
    {
        Queue::fake();
        $connector = $this->files();
        $connector->addFolder('d1', 'Campaigns');
        $connection = $this->plainConnection();

        // Without {@see UsesFolderIds} the path is the ID, so the listing of the child asks the
        // connector for that path and gets an empty page.
        $listing = app(Remote::class)->listing($connection, $connection->mountPath()->child('Campaigns'));
        $this->assertSame([], $listing['remote']);
    }
}

/** An in-memory remote tree, without search, feeds or a change feed. */
trait PlainTree
{
    /** @var array<string, RemoteItem> */
    public array $items = [];

    /** @var array<string, string> */
    public array $bytes = [];

    public ?RemoteChanges $changeFeed = null;

    public ?string $failure = null;

    public bool $failing = false;

    /** @var list<string> */
    public array $calls = [];

    public function addFolder(string $id, string $name, ?string $parent = null): self
    {
        $this->items[$id] = new RemoteItem(id: $id, parent: $parent, name: $name, folder: true);

        return $this;
    }

    public function addFile(string $id, string $name, string $bytes, ?string $parent = null, ?string $version = null, ?string $modified = null, ?string $mime = null): self
    {
        $mime ??= \Cabinet\Support\Files::mimeOfName($name) ?? 'application/octet-stream';
        $this->items[$id] = new RemoteItem(
            id: $id,
            parent: $parent,
            name: $name,
            folder: false,
            kind: \Cabinet\Kind::ofFile($mime, $name),
            mime: $mime,
            size: strlen($bytes),
            version: $version ?? 'v1',
            modified: $modified ?? '2026-12-10T09:00:00Z',
            webUrl: 'https://plain.example/'.$id,
        );
        $this->bytes[$id] = $bytes;

        return $this;
    }

    public function remove(string $id): void
    {
        unset($this->items[$id], $this->bytes[$id]);
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        $this->guard();
        $this->calls[] = 'list:'.($folder === '' ? 'null' : ($folder ?? 'null'));
        if ($this->failing) {
            throw new RemoteFailed('the folder is gone', missing: true);
        }
        // A connector without folder IDs gets the path: the mount root is `''`.
        $folder = $folder === '' ? null : $folder;
        $items = array_values(array_filter($this->items, fn (RemoteItem $item) => $item->parent === $folder));

        return new RemotePage($items);
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        $this->guard();

        return $this->items[$id] ?? null;
    }

    public function read(Connection $connection, string $id)
    {
        $this->guard();
        $stream = fopen('php://temp', 'w+b');
        fwrite($stream, $this->bytes[$id]);
        rewind($stream);

        return $stream;
    }

    private function guard(): void
    {
        if ($this->failure !== null) {
            throw new RemoteFailed($this->failure);
        }
    }
}

/** A connector with thumbnails and no search of its own. */
class PlainConnector extends \Cabinet\Connectors\BaseConnector implements SupportsThumbnails
{
    use PlainTree;

    public function name(): string
    {
        return 'plain';
    }

    /** @return list<Capability> */
    public function capabilities(): array
    {
        return [Capability::Thumbnails];
    }

    public function thumbnail(Connection $connection, string $id, int $size): ?RemoteThumbnail
    {
        return new RemoteThumbnail("\x89PNG\r\n\x1a\nplain", 'image/png');
    }
}

/** A connector with no optional parts at all: not even a thumbnail. */
class MinimalConnector extends \Cabinet\Connectors\BaseConnector
{
    use PlainTree;

    public function name(): string
    {
        return 'minimal';
    }
}

/** A connector whose read gives nothing. */
class NoStreamConnector extends PlainConnector
{
    public function read(Connection $connection, string $id)
    {
        return null;
    }
}

/** A connector whose read throws something that is not a {@see RemoteFailed}. */
class ThrowingConnector extends PlainConnector
{
    public function read(Connection $connection, string $id)
    {
        throw new \RuntimeException('the bytes are unreadable');
    }
}
