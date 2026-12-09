<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Cabinet;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\RemoteChanges;
use Cabinet\Events\RemoteSynced;
use Cabinet\Folder;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\ListingRef;
use Cabinet\Tests\TestCase;
use Illuminate\Console\Scheduling\Schedule;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Queue;
use Illuminate\Support\Facades\Storage;
use League\Flysystem\Filesystem as Flysystem;
use League\Flysystem\InMemory\InMemoryFilesystemAdapter;
use PHPUnit\Framework\Attributes\Test;

final class SyncTest extends TestCase
{
    use HasConnections;

    /** A connection with one ready entry of `f1`. */
    private function ready(string $policy = 'keep', string $name = 'front.png', ?string $bytes = null): array
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', $name, $bytes ?? self::png(4, 4), null, 'v1');
        $connection = $this->connection('connections/marketing', 'fake', [], null, null, ['on_change' => 'update', 'on_delete' => $policy]);
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);

        return [$fake, $connection, $entry];
    }

    #[Test]
    public function the_command_reads_the_change_feed_stores_the_cursor_and_copies_the_new_version(): void
    {
        [$fake, $connection, $entry] = $this->ready();
        $new = self::png(8, 8);
        $fake->addFile('f1', 'front.png', $new, null, 'v2');
        $fake->changeFeed = new RemoteChanges(changed: [$fake->items['f1']], cursor: 'cursor-2');
        Event::fake([RemoteSynced::class]);

        $this->artisan('cabinet:sync')->assertSuccessful();

        $entry->refresh();
        $connection->refresh();
        $this->assertSame('v2', $entry->version);
        $this->assertSame('ready', $entry->sync_state);
        $this->assertSame($new, Storage::disk((string) $entry->disk)->get((string) $entry->path));
        $this->assertSame('cursor-2', $connection->cursor);
        $this->assertNotNull($connection->synced_at);
        Event::assertDispatched(RemoteSynced::class, fn (RemoteSynced $event) => $event->entry->id === $entry->id && $event->change === 'updated');
    }

    #[Test]
    public function the_command_stats_the_entries_of_a_connector_without_a_change_feed(): void
    {
        $filesystem = new Flysystem(new InMemoryFilesystemAdapter);
        $filesystem->write('brief.pdf', self::PDF);
        $connector = app(Cabinet::class)->connectorNamed('sftp');
        $connector->using($filesystem);
        $connection = $this->connection('connections/files', 'sftp', ['host' => 'files.example', 'username' => 'me'], ['password' => 'secret']);
        Queue::fake();
        $entry = Folder::at('connections/files')->useRemote($connection, 'brief.pdf');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);

        $filesystem->write('brief.pdf', self::PDF."\nmore");
        $this->artisan('cabinet:sync')->assertSuccessful();

        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);
        $this->assertSame(strlen(self::PDF."\nmore"), $entry->size);
        $this->assertSame(self::PDF."\nmore", Storage::disk((string) $entry->disk)->get((string) $entry->path));
    }

    #[Test]
    public function a_deleted_remote_file_is_missing_under_the_keep_policy(): void
    {
        [$fake, , $entry] = $this->ready('keep');
        $fake->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');
        Event::fake([RemoteSynced::class]);

        $this->artisan('cabinet:sync')->assertSuccessful();

        $entry->refresh();
        $this->assertSame('missing', $entry->sync_state);
        $this->assertNotNull($entry->path);
        Event::assertDispatched(RemoteSynced::class, fn (RemoteSynced $event) => $event->change === 'missing');
    }

    #[Test]
    public function a_deleted_remote_file_is_detached_under_the_detach_policy(): void
    {
        [$fake, , $entry] = $this->ready('detach');
        $fake->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');
        Event::fake([RemoteSynced::class]);

        $this->artisan('cabinet:sync')->assertSuccessful();

        $entry->refresh();
        $this->assertNull($entry->connection_id);
        $this->assertSame('disk', $entry->source);
        $this->assertNotNull($entry->path);
        Event::assertDispatched(RemoteSynced::class, fn (RemoteSynced $event) => $event->change === 'detached');
    }

    #[Test]
    public function a_deleted_remote_file_is_deleted_under_the_delete_policy(): void
    {
        [$fake, , $entry] = $this->ready('delete');
        $fake->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');
        Event::fake([RemoteSynced::class]);

        $this->artisan('cabinet:sync')->assertSuccessful();

        $this->assertDatabaseMissing('cabinet_entries', ['id' => $entry->id]);
        Event::assertDispatched(RemoteSynced::class, fn (RemoteSynced $event) => $event->change === 'deleted');
    }

    #[Test]
    public function a_deleted_remote_file_that_a_reference_restricts_is_missing(): void
    {
        [$fake, $connection, $entry] = $this->ready('delete', 'brief.pdf', self::PDF);
        $listing = Listing::query()->create(['id' => 1, 'title' => 'Acme']);
        $listing->references(ListingRef::Contract)->attach($entry);
        $fake->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');
        Event::fake([RemoteSynced::class]);

        $this->artisan('cabinet:sync')->assertSuccessful();

        $entry->refresh();
        $this->assertSame('missing', $entry->sync_state);
        $this->assertDatabaseHas('cabinet_entries', ['id' => $entry->id]);
        Event::assertDispatched(RemoteSynced::class, fn (RemoteSynced $event) => $event->change === 'missing');
    }

    #[Test]
    public function the_entry_policy_overrides_the_connection_policy(): void
    {
        [$fake, , $entry] = $this->ready('delete');
        $entry->forceFill(['policy' => ['on_change' => 'keep', 'on_delete' => 'keep']])->save();
        $fake->changeFeed = new RemoteChanges(deleted: ['f1'], cursor: 'cursor-2');

        $this->artisan('cabinet:sync')->assertSuccessful();

        $entry->refresh();
        $this->assertSame('missing', $entry->sync_state);
    }

    #[Test]
    public function a_failed_copy_is_retried_below_five_attempts(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        $entry->forceFill(['sync_state' => 'failed', 'metadata' => ['error' => ['message' => 'away', 'attempts' => 4]]])->save();
        $fake->failure = 'away';

        $this->artisan('cabinet:sync')->assertSuccessful();
        $entry->refresh();
        $this->assertSame(5, $entry->metadata['error']['attempts']);

        $this->artisan('cabinet:sync')->assertSuccessful();
        $entry->refresh();
        $this->assertSame(5, $entry->metadata['error']['attempts'], 'five attempts is the end');
    }

    #[Test]
    public function a_failed_connection_is_skipped_by_the_schedule(): void
    {
        [$fake, $connection, $entry] = $this->ready();
        $connection->forceFill(['state' => 'failed'])->save();
        $entry->forceFill(['sync_state' => 'pending'])->save();
        $fake->calls = [];

        $this->artisan('cabinet:sync')->assertSuccessful();

        $this->assertSame([], $fake->calls, 'a failed connection is not read');
        $entry->refresh();
        $this->assertSame('pending', $entry->sync_state);
    }

    #[Test]
    public function the_command_is_scheduled_by_the_configuration(): void
    {
        $events = collect(app(Schedule::class)->events())
            ->filter(fn ($event) => is_string($event->command) && str_contains($event->command, 'cabinet:sync'));
        $this->assertCount(1, $events);
        $this->assertSame('*/15 * * * *', $events->first()->expression);
    }

    #[Test]
    public function the_manual_sync_of_a_failed_connection_makes_it_active_again(): void
    {
        [$fake, $connection, $entry] = $this->ready();
        $connection->forceFill(['state' => 'failed', 'error' => 'away'])->save();
        $fake->failure = null;

        app(Remote::class)->sync($connection);
        $connection->refresh();
        $this->assertSame('active', $connection->state);
        $this->assertNull($connection->error);
        $this->assertNotNull($connection->synced_at);
    }
}
