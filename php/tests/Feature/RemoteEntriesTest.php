<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Remote;
use Cabinet\Folder;
use Cabinet\Jobs\CopyRemoteEntry;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Queue;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class RemoteEntriesTest extends TestCase
{
    use HasConnections;

    #[Test]
    public function using_a_remote_file_makes_a_pending_entry_and_the_job_copies_it(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $png = self::png(6, 4);
        $fake->addFile('f1', 'front.png', $png, null, 'v7');
        $connection = $this->connection('connections/marketing', 'fake', ['site' => 'acme'], ['token' => 't']);

        $created = $this->postJson('/cabinet/remote-entries', ['connection' => $connection->id, 'item' => 'f1'])
            ->assertCreated()
            ->assertJsonPath('replaced', [])
            ->assertJsonPath('entry.source', 'fake')
            ->assertJsonPath('entry.folder', 'connections/marketing')
            ->assertJsonPath('entry.name', 'front.png')
            ->assertJsonPath('entry.kind', 'image')
            ->assertJsonPath('entry.sync.state', 'pending')
            ->assertJsonPath('entry.sync.version', 'v7')
            ->assertJsonPath('entry.sync.error', null)
            ->assertJsonPath('entry.info.title', 'front.png')
            ->assertJsonPath('entry.info.url', 'https://fake.example/f1')
            ->assertJsonPath('entry.info.thumbnail', "/cabinet/connections/{$connection->id}/thumbnails/f1");
        Queue::assertPushed(CopyRemoteEntry::class);
        $entry = Entry::query()->findOrFail($created->json('entry.id'));
        $this->assertNull($entry->path);

        (new CopyRemoteEntry($entry))->handle(app(Remote::class));
        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);
        $this->assertSame('image/png', $entry->mime);
        $this->assertSame(strlen($png), $entry->size);
        $this->assertSame(hash('sha256', $png), $entry->checksum);
        $this->assertSame($png, Storage::disk((string) $entry->disk)->get((string) $entry->path));
        $this->assertNotNull($entry->synced_at);
        $this->assertSame('cabinet/'.$entry->id.'/original.png', $entry->path);

        // The second use gives the entry that exists, as step 1 of section 9.4.
        $this->postJson('/cabinet/remote-entries', ['connection' => $connection->id, 'item' => 'f1'])
            ->assertCreated()->assertJsonPath('entry.id', $entry->id)->assertJsonPath('replaced', []);
        $this->assertDatabaseCount('cabinet_entries', 1);
    }

    #[Test]
    public function the_rules_of_the_target_folder_are_checked(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake', [], null, ['accepts' => ['pdf']]);

        $this->postJson('/cabinet/remote-entries', ['connection' => $connection->id, 'item' => 'f1'])
            ->assertUnprocessable()->assertExactJson(['message' => 'this folder accepts pdf, not image']);
        $this->assertDatabaseCount('cabinet_entries', 0);
    }

    #[Test]
    public function a_remote_file_that_is_too_large_fails_the_copy(): void
    {
        Queue::fake();
        config(['cabinet.remote_max_megabytes' => 1]);
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'big.bin', str_repeat('x', 2 * 1048576));
        $connection = $this->connection('connections/marketing', 'fake');

        $created = $this->postJson('/cabinet/remote-entries', ['connection' => $connection->id, 'item' => 'f1'])->assertCreated();
        $entry = Entry::query()->findOrFail($created->json('entry.id'));
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('failed', $entry->sync_state);
        $this->assertSame('this remote file is larger than CABINET_REMOTE_MAX_MEGABYTES (1 MB)', $entry->metadata['error']['message']);
    }

    #[Test]
    public function a_failed_copy_records_the_error_and_the_attempts(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        $remote = app(Remote::class);

        $fake->failure = 'the remote system is away';
        $remote->copy($entry);
        $entry->refresh();
        $this->assertSame('failed', $entry->sync_state);
        $this->assertSame(['message' => 'the remote system is away', 'attempts' => 1], $entry->metadata['error']);
        $this->assertSame('the remote system is away', $entry->data()['sync']['error']);

        $fake->failure = null;
        $remote->copy($entry);
        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);
        $this->assertArrayNotHasKey('error', $entry->metadata);
    }

    #[Test]
    public function a_failed_connection_keeps_the_copies_of_its_entries(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();

        $fake->failure = 'the token is no longer valid';
        $fake->authenticationFailure = true;
        app(Remote::class)->sync($connection);
        $connection->refresh();
        $this->assertSame('failed', $connection->state);
        $this->assertSame('the token is no longer valid', $connection->error);
        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);
        $this->assertNotNull($entry->path);
    }

    #[Test]
    public function copy_to_cabinet_makes_a_local_entry(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');

        $this->postJson('/cabinet/actions/copy-to-cabinet', ['entries' => [$entry->id], 'input' => ['folder' => 'archive']])
            ->assertOk()
            ->assertJsonPath('refresh', true)
            ->assertJsonPath('entries.0.folder', 'archive')
            ->assertJsonPath('entries.0.source', 'disk')
            ->assertJsonPath('entries.0.sync', null);
        $copy = Entry::query()->where('folder', 'archive')->firstOrFail();
        $this->assertNull($copy->connection_id);
        $this->assertNull($copy->external_id);
        $this->assertSame(self::png(4, 4), Storage::disk((string) $copy->disk)->get((string) $copy->path));
    }

    #[Test]
    public function detach_makes_a_remote_entry_local(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');

        $this->postJson('/cabinet/actions/detach', ['entries' => [$entry->id]])
            ->assertOk()
            ->assertJsonPath('refresh', true)
            ->assertJsonPath('entries.0.source', 'disk')
            ->assertJsonPath('entries.0.sync', null);
        $entry->refresh();
        $this->assertNull($entry->connection_id);
        $this->assertNull($entry->external_id);
        $this->assertSame(self::png(4, 4), Storage::disk((string) $entry->disk)->get((string) $entry->path));
    }

    #[Test]
    public function refresh_stats_a_remote_entry_again_and_copies_a_new_version(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4), null, 'v1');
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('v1', $entry->version);

        $new = self::png(8, 8);
        $fake->addFile('f1', 'front.png', $new, null, 'v2');
        $this->postJson('/cabinet/actions/refresh', ['entries' => [$entry->id]])->assertOk()->assertJsonPath('refresh', true);
        $entry->refresh();
        $this->assertSame('v2', $entry->version);
        $this->assertSame('ready', $entry->sync_state);
        $this->assertSame($new, Storage::disk((string) $entry->disk)->get((string) $entry->path));
    }

    #[Test]
    public function a_pending_remote_entry_previews_the_connector_thumbnail(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');

        $thumbnail = "/cabinet/connections/{$connection->id}/thumbnails/f1";
        $this->assertSame(['type' => 'image', 'url' => $thumbnail], $entry->preview()->toArray());
        $this->assertSame($thumbnail, $entry->url('thumb'));
    }

    #[Test]
    public function use_remote_works_from_code(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $fake->addFile('f2', 'brief.pdf', self::PDF);
        $connection = $this->connection('connections/marketing', 'fake');

        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        $this->assertSame('fake', $entry->source);
        $this->assertSame($connection->id, $entry->connection_id);
        $this->assertSame('f1', $entry->external_id);
        $this->assertSame('pending', $entry->sync_state);
        Queue::assertPushed(CopyRemoteEntry::class);

        // Code can put the copy in another folder of the mount.
        $other = Folder::at('connections/marketing/Campaigns')->useRemote($connection, 'f2');
        $this->assertSame('connections/marketing/Campaigns', $other->folder);

        // A folder outside the mount is refused, as the Rust reference.
        $this->assertThrows(
            fn () => Folder::at('archive')->useRemote($connection, 'f3'),
            \Cabinet\Exceptions\Rejected::class,
            '`archive` isn\'t inside the mount `connections/marketing`',
        );
    }
}
