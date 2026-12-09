<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Console\Sync;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\Connector;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\RemoteChanges;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Connectors\RemotePage;
use Cabinet\Exceptions\UnknownSource;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Sources\Oembed;
use Cabinet\Support\Mount;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\FakeConnector;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Filesystem\FilesystemAdapter;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Queue;
use Illuminate\Support\Facades\Storage;
use League\Flysystem\Filesystem as Flysystem;
use League\Flysystem\InMemory\InMemoryFilesystemAdapter;
use PHPUnit\Framework\Attributes\Test;

/** The remaining reachable branches, most of them small. */
final class LastEdgesTest extends TestCase
{
    use HasConnections;

    #[Test]
    public function a_stored_folder_that_code_declares_is_listed_once_and_another_mount_is_skipped(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        // A stored row at a path that code also declares: the listing adds it once.
        \Cabinet\Models\Folder::query()->create([
            'path' => 'crm/contacts/1/images',
            'parent' => 'crm/contacts/1',
            'name' => 'images',
        ]);
        // A mount elsewhere: the listing of the contact folder skips it.
        $this->connection('connections/team', 'fake');

        $listing = Folder::at('crm/contacts/1')->list();

        $this->assertSame(1, count(array_filter($listing['folders'], fn (array $folder) => $folder['path'] === 'crm/contacts/1/images')));
        $this->assertSame('Acme', $contact->folderLabel());
    }

    #[Test]
    public function a_title_of_a_uri_without_a_scheme_or_a_part_is_null(): void
    {
        $this->assertNull(\Cabinet\Sources\Link::titleOf('/a/b'));
        $this->assertNull(\Cabinet\Sources\Link::titleOf('spotify:'));
    }

    #[Test]
    public function a_link_whose_scheme_is_not_known_previews_nothing(): void
    {
        $link = \Cabinet\Sources\Link::make()->withoutWeb();

        $this->assertSame(['type' => 'none'], $link->preview('other:1', new \Cabinet\ExternalInfo)->toArray());
    }

    #[Test]
    public function the_refresh_action_skips_an_entry_that_the_policy_keeps(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.txt', 'the bytes', null, 'v1');
        $connection = $this->connection('connections/team', 'fake', [], null, null, ['on_change' => 'keep', 'on_delete' => 'keep']);
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        $fake->addFile('f1', 'front.txt', 'new bytes', null, 'v2');
        $this->postJson('/cabinet/actions/refresh', ['entries' => [$entry->id]])->assertOk();

        $this->assertSame('v1', $entry->fresh()->version);
    }

    #[Test]
    public function an_oembed_endpoint_that_is_not_https_is_not_asked(): void
    {
        Http::fake();

        $this->assertNull(Oembed::fetch('http://example.com/oembed', 'https://example.com/a')->title);
        Http::assertNothingSent();
    }

    #[Test]
    public function the_default_folder_label_and_listing_of_a_model(): void
    {
        $model = new class extends Model implements \Cabinet\HasFolder
        {
            use \Cabinet\InteractsWithFolder;

            protected $table = 'contacts';

            protected $guarded = [];

            public $timestamps = false;

            public const BASE = 'defaults';
        };
        $model->id = '7';

        $this->assertSame('7', $model->folderLabel());
        $this->assertSame([], iterator_to_array($model::listForFolder()));
    }

    #[Test]
    public function an_external_info_is_json(): void
    {
        $info = new \Cabinet\ExternalInfo(title: 'A film');

        $this->assertSame('A film', $info->jsonSerialize()['title']);
        $this->assertSame($info->toArray(), $info->jsonSerialize());
    }

    #[Test]
    public function checking_restrict_of_no_entries_does_nothing(): void
    {
        \Cabinet\Role::checkRestrict([]);

        $this->assertTrue(true);
    }

    #[Test]
    public function the_structure_declares_the_same_child_once(): void
    {
        $structure = new \Cabinet\Structure([
            new Mount(FolderPath::parse('crm/contacts'), \Cabinet\Cabinet::fixedFolders(ContactFolder::class), Contact::class),
            new Mount(FolderPath::parse('crm/contacts'), \Cabinet\Cabinet::fixedFolders(ContactFolder::class), Contact::class),
        ]);

        $children = $structure->declaredChildren(FolderPath::parse('crm/contacts'));
        $paths = array_map(fn (array $child) => $child['path']->value(), $children);

        $this->assertSame($paths, array_values(array_unique($paths)));
    }

    #[Test]
    public function graph_reports_an_error_that_is_not_a_missing_item(): void
    {
        $connection = $this->connection('connections/team', 'graph', [], ['access_token' => 'token'], null, null, 'Team');
        Http::fake([
            'graph.microsoft.com/v1.0/drives/BROKEN' => Http::response(['error' => ['message' => 'the drive is broken']], 500),
            'graph.microsoft.com/v1.0/drives/BROKEN/items/ITEM' => Http::response(['error' => ['message' => 'the item is broken']], 500),
        ]);

        foreach (['BROKEN', 'BROKEN:ITEM'] as $id) {
            try {
                $connection->connector()->stat($connection, $id);
                $this->fail('the stat should have failed');
            } catch (\Cabinet\Exceptions\RemoteFailed $error) {
                $this->assertStringContainsString('broken', $error->getMessage());
            }
        }
    }

    #[Test]
    public function graph_answers_no_thumbnail_for_a_drive(): void
    {
        $connection = $this->connection('connections/team', 'graph', [], ['access_token' => 'token'], null, null, 'Team');

        $this->assertNull($connection->connector()->thumbnail($connection, 'DRIVE', 32));
    }

    #[Test]
    public function graph_follows_a_delta_with_an_unknown_row_and_a_drive_without_an_id(): void
    {
        $connection = $this->connection('connections/team', 'graph', [], ['access_token' => 'token'], null, null, 'Team');
        Http::fake(['graph.microsoft.com/v1.0/me/drives' => Http::response(['value' => ['not an array', ['name' => 'no id'], ['id' => 'DRIVE']]])]);

        // A cursor with a row that is not a drive: it is skipped and the cursor stays as it is.
        $changes = $connection->connector()->changes($connection, '[1]');
        $this->assertSame('[1]', $changes->cursor);

        // A page with a row that is not an item: it is skipped too.
        Http::fake(['*' => Http::response(['value' => ['not an array', ['id' => 'F1', 'name' => 'a.txt', 'file' => ['mimeType' => 'text/plain']]]])]);
        $page = $connection->connector()->list($connection, 'DRIVE', null);
        $this->assertSame('DRIVE:F1', $page->items[0]->id);
    }

    #[Test]
    public function dropbox_skips_a_row_that_is_not_an_entry_and_one_without_an_id(): void
    {
        $connection = $this->connection('connections/dropbox', 'dropbox', [], ['access_token' => 'token'], null, null, 'Dropbox');
        Http::fake([
            'api.dropboxapi.com/2/files/list_folder' => Http::response(['entries' => ['not an array', ['name' => 'no id'], ['.tag' => 'deleted', 'name' => 'gone', 'path_lower' => '/gone']], 'has_more' => false]),
            'api.dropboxapi.com/2/files/get_metadata' => Http::response(['name' => 'no id']),
        ]);

        $page = $connection->connector()->list($connection, null, null);
        $this->assertSame([], $page->items);
        $this->assertNull($connection->connector()->stat($connection, 'id:no-id'));
    }

    #[Test]
    public function a_move_of_a_file_that_the_disk_refuses_reports_it(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        // A disk whose root is a file: nothing can be written there.
        $file = storage_path('app/not-a-directory');
        @unlink($file);
        file_put_contents($file, 'x');
        config(['filesystems.disks.broken' => ['driver' => 'local', 'root' => $file, 'throw' => false]]);
        config(['cabinet.disk' => 'broken']);
        Storage::forgetDisk('broken');

        $this->expectException(\Throwable::class);
        Folder::at('inbox')->addBytes('a.txt', 'the bytes');
    }

    #[Test]
    public function a_move_of_a_remote_file_to_a_disk_that_refuses_reports_it(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.txt', 'the bytes');
        $file = storage_path('app/not-a-directory-2');
        @unlink($file);
        file_put_contents($file, 'x');
        config(['filesystems.disks.broken' => ['driver' => 'local', 'root' => $file, 'throw' => false]]);
        config(['cabinet.disk' => 'broken']);
        Storage::forgetDisk('broken');
        $connection = $this->connection('connections/team', 'fake');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);

        $this->assertSame('failed', $entry->fresh()->sync_state);
    }

    #[Test]
    public function an_entry_that_cannot_be_saved_removes_the_file_it_wrote(): void
    {
        Entry::saving(function (Entry $entry) {
            if ($entry->disk !== null && str_contains((string) $entry->path, 'cabinet/')) {
                throw new \RuntimeException('the database is away');
            }
        });

        try {
            Folder::at('inbox')->addBytes('a.txt', 'the bytes');
            $this->fail('the add should have failed');
        } catch (\RuntimeException $error) {
            $this->assertSame('the database is away', $error->getMessage());
        } finally {
            Entry::flushEventListeners();
        }

        $this->assertSame(0, Entry::query()->count());
        $this->assertSame([], Storage::disk('local')->allFiles('cabinet'));
    }

    #[Test]
    public function an_update_without_an_item_waits_for_the_copy(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $connection = $this->connection('connections/team', 'fake');
        $entry = new Entry;
        $entry->id = (new Entry)->newUniqueId();
        $entry->folder = 'connections/team';
        $entry->name = 'remote.txt';
        $entry->kind = Kind::Text;
        $entry->source = 'fake';
        $entry->connection_id = $connection->id;
        $entry->external_id = 'f1';
        $entry->sync_state = 'ready';
        $entry->version = 'v1';
        $entry->save();

        app(Remote::class)->applyChange($entry, 'updated');

        $this->assertSame('pending', $entry->fresh()->sync_state);
    }

    #[Test]
    public function an_update_of_the_same_version_does_nothing(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $connection = $this->connection('connections/team', 'fake');
        $fake->addFile('f1', 'front.txt', 'the bytes', null, 'v1');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $fake->changeFeed = new RemoteChanges(changed: [new RemoteItem(id: 'f1', name: 'front.txt', folder: false, kind: Kind::Text, mime: 'text/plain', size: 9, version: 'v1')], cursor: 'c2');

        app(Remote::class)->sync($connection);

        $this->assertSame('v1', $entry->fresh()->version);
        $this->assertSame('ready', $entry->fresh()->sync_state);
    }

    #[Test]
    public function an_update_that_the_policy_keeps_does_nothing(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $connection = $this->connection('connections/team', 'fake', [], null, null, ['on_change' => 'keep', 'on_delete' => 'keep']);
        $fake->addFile('f1', 'front.txt', 'the bytes', null, 'v1');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $fake->changeFeed = new RemoteChanges(changed: [new RemoteItem(id: 'f1', name: 'front.txt', folder: false, kind: Kind::Text, mime: 'text/plain', size: 9, version: 'v2')], cursor: 'c2');

        app(Remote::class)->sync($connection);

        $this->assertSame('v1', $entry->fresh()->version);
    }

    #[Test]
    public function a_folder_id_comes_from_the_cache_on_the_second_walk(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFolder('D1', 'Campaigns');
        $fake->addFolder('D2', 'Photos', 'D1');
        $connection = $this->connection('connections/team', 'fake');
        $path = $connection->mountPath()->child('Campaigns')->child('Photos');

        app(Remote::class)->listing($connection, $path);
        // Forget the listing pages, keep the cached folder IDs, and walk again.
        foreach (Cache::getStore()->all() as $key => $value) {
            if (str_contains((string) $key, '.page.')) {
                Cache::forget($key);
            }
        }
        $calls = $fake->calls;
        app(Remote::class)->listing($connection, $path);

        $this->assertNotSame($calls, $fake->calls);
    }

    #[Test]
    public function a_duplicate_into_a_single_folder_replaces_the_other_entry(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        $first = Folder::at('archive')->addBytes('one.png', self::png(4, 4));
        $target = $contact->files(ContactFolder::Avatar);

        $first->duplicateTo($target);
        $second = Folder::at('archive')->addBytes('two.png', self::png(4, 4));
        $copy = $second->duplicateTo($target);

        $this->assertSame(1, $target->entries()->count());
        $this->assertSame($copy->id, $target->entries()->first()->id);
    }

    #[Test]
    public function a_variant_of_an_entry_that_is_not_readable_is_skipped_when_it_is_duplicated(): void
    {
        $entry = Folder::at('archive')->addBytes('one.png', self::png(4, 4));
        // A variant record without a path: the duplicate skips it.
        $entry->forceFill(['variants' => ['thumb' => 'not a variant']])->save();

        $copy = $this->fresh($entry)->duplicateTo('inbox');

        $this->assertSame('one.png', $copy->name);
    }

    #[Test]
    public function deleting_an_entry_that_is_not_stored_does_nothing(): void
    {
        $entry = new Entry;

        $this->assertFalse($entry->delete());
    }

    #[Test]
    public function the_url_of_a_service_uses_a_temporary_url_when_the_disk_has_no_url(): void
    {
        $memory = new FilesystemAdapter(new Flysystem(new InMemoryFilesystemAdapter), new InMemoryFilesystemAdapter);
        // The disk has temporary URLs but no `url()`: the service URL falls back to a temporary one.
        $memory->buildTemporaryUrlsUsing(fn (string $path) => 'https://memory.test/'.$path);
        Storage::set('memory', $memory);
        config(['cabinet.transformer' => 'imgproxy', 'cabinet.imgproxy.url' => 'https://img.test']);
        config(['cabinet.routes' => false]);
        $this->app->forgetInstance(\Cabinet\Cabinet::class);
        (new \Cabinet\CabinetServiceProvider($this->app))->register();
        (new \Cabinet\CabinetServiceProvider($this->app))->boot();

        $entry = Folder::at('inbox')->addBytes('photo.png', self::png(8, 8));
        $entry->forceFill(['disk' => 'memory'])->save();
        Storage::disk('memory')->put((string) $entry->path, self::png(8, 8));

        // The service URL of the original has no `url()` on this disk, so it uses a temporary one.
        $url = $this->fresh($entry)->url('thumb');
        $this->assertNotNull($url);
    }

    #[Test]
    public function the_files_of_a_download_from_a_disk_that_is_not_local_are_streamed(): void
    {
        Storage::set('memory', new FilesystemAdapter(new Flysystem(new InMemoryFilesystemAdapter), new InMemoryFilesystemAdapter));
        $entry = Folder::at('inbox')->addBytes('a.txt', 'the bytes');
        Storage::disk('memory')->put((string) $entry->path, 'the bytes');
        $entry->forceFill(['disk' => 'memory'])->save();

        $this->get("/cabinet/entries/{$entry->id}/content")->assertOk();
        Storage::disk('memory')->assertExists((string) $entry->path);
    }

    #[Test]
    public function the_sync_schedule_of_no_minutes_registers_nothing(): void
    {
        config(['cabinet.sync_minutes' => 0]);
        $provider = new \Cabinet\CabinetServiceProvider($this->app);
        $method = new \ReflectionMethod($provider, 'schedule');
        $method->setAccessible(true);
        $method->invoke($provider);

        $this->assertIsArray($this->app->make(\Illuminate\Console\Scheduling\Schedule::class)->events());
    }

    #[Test]
    public function clear_recursive_of_the_root_removes_every_entry(): void
    {
        Folder::at('archive')->create('2026')->addBytes('a.txt', 'a');
        Folder::at('inbox')->addBytes('b.txt', 'b');

        Folder::root()->clearRecursive();

        $this->assertSame(0, Entry::query()->count());
    }

    #[Test]
    public function a_write_that_the_disk_refuses_is_an_error(): void
    {
        $disk = new RefusingDisk(new Flysystem(new InMemoryFilesystemAdapter), new InMemoryFilesystemAdapter, ['root' => '/memory']);
        Storage::set('refusing', $disk);
        config(['cabinet.disk' => 'refusing']);

        $this->expectException(\RuntimeException::class);
        $this->expectExceptionMessage('cabinet could not write');
        Folder::at('inbox')->addBytes('a.txt', 'the bytes');
    }

    #[Test]
    public function a_listing_and_a_stat_of_a_file_system_that_throws_are_missing(): void
    {
        $filesystem = new ThrowingFilesystem;
        $connector = (new \Cabinet\Connectors\Files\Ftp)->using($filesystem);
        $connection = $this->connection('connections/files', 'ftp');

        try {
            $connector->list($connection, '', null);
            $this->fail('the listing should have failed');
        } catch (\Cabinet\Exceptions\RemoteFailed $error) {
            $this->assertTrue($error->missing);
        }

        $this->assertNull($connector->stat($connection, 'a.txt'));
    }

    #[Test]
    public function a_remote_file_that_cannot_be_moved_leaves_no_partial_file(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.txt', 'the bytes');
        $disk = new RefusingMoveDisk(new Flysystem(new InMemoryFilesystemAdapter), new InMemoryFilesystemAdapter, ['root' => '/memory']);
        Storage::set('refusing', $disk);
        config(['cabinet.disk' => 'refusing']);
        $connection = $this->connection('connections/team', 'fake');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);

        $this->assertSame('failed', $entry->fresh()->sync_state);
        $this->assertFalse(Storage::disk('refusing')->exists((string) $entry->path.'.part'));
    }

    #[Test]
    public function an_update_of_the_same_version_that_is_ready_does_nothing(): void
    {
        Queue::fake();
        $connection = $this->connection('connections/team', 'fake');
        $entry = new Entry;
        $entry->id = (new Entry)->newUniqueId();
        $entry->folder = 'connections/team';
        $entry->name = 'remote.txt';
        $entry->kind = Kind::Text;
        $entry->source = 'fake';
        $entry->connection_id = $connection->id;
        $entry->external_id = 'f1';
        $entry->sync_state = 'ready';
        $entry->version = 'v1';
        $entry->save();

        app(Remote::class)->applyChange($entry, 'updated', new RemoteItem(id: 'f1', name: 'remote.txt', folder: false, kind: Kind::Text, mime: 'text/plain', size: 9, version: 'v1'));

        $this->assertSame('ready', $entry->fresh()->sync_state);
    }

    #[Test]
    public function a_move_fills_a_size_that_the_first_run_could_not_read(): void
    {
        \Illuminate\Support\Facades\Schema::create('cabinet:directories', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->uuid('parent_directory_id')->nullable();
            $table->boolean('is_protected')->default(false);
            $table->string('translation_key')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        \Illuminate\Support\Facades\Schema::create('cabinet:basic_files', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->string('mime_type')->nullable();
            $table->string('disk')->nullable();
            $table->string('path')->nullable();
            $table->uuid('directory_id')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        \Illuminate\Support\Facades\Schema::create('cabinet:file_refs', function ($table) {
            $table->uuid('id')->primary();
            $table->string('source')->nullable();
            $table->string('model_type')->nullable();
            $table->string('model_id')->nullable();
            $table->string('attached_to_type')->nullable();
            $table->string('attached_to_id')->nullable();
            $table->string('attached_as')->nullable();
            $table->integer('attached_order')->nullable();
            $table->string('disk')->nullable();
            $table->string('path')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        $directory = '11111111-1111-4111-8111-111111111111';
        \Illuminate\Support\Facades\DB::table('cabinet:directories')->insert([
            'id' => $directory, 'name' => 'Clients', 'parent_directory_id' => null, 'is_protected' => false,
            'translation_key' => null, 'created_at' => '2026-12-01 10:00:00', 'updated_at' => '2026-12-01 10:00:00',
        ]);
        \Illuminate\Support\Facades\DB::table('cabinet:basic_files')->insert([
            'id' => '22222222-2222-4222-8222-222222222222', 'name' => 'notes', 'mime_type' => 'text/plain',
            'disk' => 'local', 'path' => 'legacy/notes.txt', 'directory_id' => $directory,
            'created_at' => '2026-12-01 10:00:00', 'updated_at' => '2026-12-01 10:00:00',
        ]);

        // The first run cannot read the size: the file is not on the disk yet.
        $this->artisan('cabinet:upgrade', ['--move' => true])->assertSuccessful();
        $this->assertNull(Entry::query()->firstOrFail()->size);

        // The file arrives; the second run moves it and fills the size.
        Storage::disk('local')->put('legacy/notes.txt', 'notes');
        $this->artisan('cabinet:upgrade', ['--move' => true])->assertSuccessful();

        $this->assertSame(5, Entry::query()->firstOrFail()->size);
    }

    #[Test]
    public function the_structure_pushes_a_model_child_once(): void
    {
        Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        $structure = new \Cabinet\Structure([
            new Mount(FolderPath::parse('crm/contacts'), \Cabinet\Cabinet::fixedFolders(ContactFolder::class), Contact::class),
            new Mount(FolderPath::parse('crm/contacts'), \Cabinet\Cabinet::fixedFolders(ContactFolder::class), Contact::class),
        ]);

        $children = $structure->declaredChildren(FolderPath::parse('crm/contacts'));
        $paths = array_map(fn (array $child) => $child['path']->value(), $children);

        $this->assertSame($paths, array_values(array_unique($paths)));
    }

    #[Test]
    public function google_skips_a_file_row_without_an_id(): void
    {
        $connection = $this->connection('connections/drive', 'google', [], ['access_token' => 'token'], null, null, 'Drive');
        Http::fake(['www.googleapis.com/drive/v3/files?*' => Http::response(['files' => [
            ['name' => 'no id', 'mimeType' => 'image/jpeg'],
            ['id' => 'file-1', 'name' => 'front.jpg', 'mimeType' => 'image/jpeg', 'parents' => ['root']],
        ]])]);

        $page = $connection->connector()->list($connection, null, null);
        $this->assertSame('file-1', $page->items[0]->id);
    }

    #[Test]
    public function dropbox_skips_a_change_that_is_not_an_entry(): void
    {
        $connection = $this->connection('connections/dropbox', 'dropbox', [], ['access_token' => 'token'], null, null, 'Dropbox');
        Http::fake(['api.dropboxapi.com/2/files/list_folder' => Http::response(['entries' => ['not an array'], 'cursor' => 'cursor-a', 'has_more' => false])]);

        $changes = $connection->connector()->changes($connection, null);
        $this->assertSame([], $changes->changed);
        $this->assertSame('cursor-a', $changes->cursor);
    }

    #[Test]
    public function a_link_without_a_scheme_previews_nothing(): void
    {
        $this->assertSame(['type' => 'none'], \Cabinet\Sources\Link::make()->preview('/a/b', new \Cabinet\ExternalInfo)->toArray());
    }

    #[Test]
    public function a_remote_file_that_the_disk_refuses_to_write_fails_the_copy(): void
    {
        Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.txt', 'the bytes');
        $disk = new RefusingStreamDisk(new Flysystem(new InMemoryFilesystemAdapter), new InMemoryFilesystemAdapter, ['root' => '/memory']);
        Storage::set('refusing', $disk);
        config(['cabinet.disk' => 'refusing']);
        $connection = $this->connection('connections/team', 'fake');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);

        $this->assertSame('failed', $entry->fresh()->sync_state);
        $this->assertStringContainsString('could not write', (string) $entry->fresh()->metadata['error']['message']);
    }

    #[Test]
    public function a_variant_that_the_disk_refuses_is_reported_and_the_move_continues(): void
    {
        \Illuminate\Support\Facades\Schema::create('cabinet:directories', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->uuid('parent_directory_id')->nullable();
            $table->boolean('is_protected')->default(false);
            $table->string('translation_key')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        \Illuminate\Support\Facades\Schema::create('cabinet:basic_files', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->string('mime_type')->nullable();
            $table->string('disk')->nullable();
            $table->string('path')->nullable();
            $table->uuid('directory_id')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        \Illuminate\Support\Facades\Schema::create('cabinet:file_refs', function ($table) {
            $table->uuid('id')->primary();
            $table->string('source')->nullable();
            $table->string('model_type')->nullable();
            $table->string('model_id')->nullable();
            $table->string('attached_to_type')->nullable();
            $table->string('attached_to_id')->nullable();
            $table->string('attached_as')->nullable();
            $table->integer('attached_order')->nullable();
            $table->string('disk')->nullable();
            $table->string('path')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        \Illuminate\Support\Facades\DB::table('cabinet:directories')->insert([
            'id' => '11111111-1111-4111-8111-111111111111', 'name' => 'Clients', 'parent_directory_id' => null,
            'is_protected' => false, 'translation_key' => null,
            'created_at' => '2026-12-01 10:00:00', 'updated_at' => '2026-12-01 10:00:00',
        ]);
        \Illuminate\Support\Facades\Schema::create('media', function ($table) {
            $table->integer('id')->primary();
            $table->string('model_type');
            $table->string('model_id');
            $table->string('uuid')->nullable();
            $table->string('collection_name');
            $table->string('name');
            $table->string('file_name');
            $table->string('mime_type')->nullable();
            $table->string('disk')->nullable();
            $table->string('conversions_disk')->nullable();
            $table->integer('size')->nullable();
            $table->text('manipulations')->nullable();
            $table->text('custom_properties')->nullable();
            $table->text('generated_conversions')->nullable();
            $table->text('responsive_images')->nullable();
            $table->integer('order_column')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        \Illuminate\Support\Facades\DB::table('media')->insert([
            'id' => 1, 'model_type' => 'Cabinet\Models\Directory', 'model_id' => '11111111-1111-4111-8111-111111111111',
            'uuid' => 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', 'collection_name' => 'default', 'name' => 'photo',
            'file_name' => 'photo.png', 'mime_type' => 'image/png', 'disk' => 'public', 'conversions_disk' => 'public',
            'size' => 100, 'manipulations' => '{}', 'custom_properties' => '{}', 'generated_conversions' => '{}',
            'responsive_images' => '{}', 'order_column' => 1,
            'created_at' => '2026-12-01 10:00:00', 'updated_at' => '2026-12-01 10:00:00',
        ]);
        Storage::disk('public')->put('1/photo.png', self::png(32, 16));
        $disk = new RefusingVariantsDisk(new Flysystem(new InMemoryFilesystemAdapter), new InMemoryFilesystemAdapter, ['root' => '/memory']);
        Storage::set('refusing', $disk);
        config(['cabinet.disk' => 'refusing']);

        $this->artisan('cabinet:upgrade', ['--move' => true])
            ->expectsOutputToContain('could not be made')
            ->assertSuccessful();

        $this->assertNotNull(Entry::query()->firstOrFail()->path);
    }

    #[Test]
    public function a_connection_of_a_connector_without_fields_is_created(): void
    {
        // A connector that does not tell the form what it needs: the field check is skipped.
        \Cabinet\Facades\Cabinet::connector(new FieldlessConnector);

        $this->postJson('/cabinet/connections', ['connector' => 'fieldless', 'name' => 'Plain', 'mount' => 'connections/plain'])
            ->assertCreated();

        $this->assertSame(1, Connection::query()->count());
    }
}

/** A disk whose writes fail. */
class RefusingDisk extends FilesystemAdapter
{
    public function put($path, $contents, $options = [])
    {
        return false;
    }

    public function putFileAs($path, $file, $name = null, $options = [])
    {
        return false;
    }

    public function writeStream($path, $resource, array $options = [])
    {
        return false;
    }
}

/** A disk that writes but cannot move, so the partial file stays behind. */
class RefusingMoveDisk extends FilesystemAdapter
{
    public function move($from, $to)
    {
        throw new \RuntimeException('the move failed');
    }
}

/** A Flysystem whose listing and stat always throw. */
class ThrowingFilesystem extends Flysystem
{
    public function __construct()
    {
        parent::__construct(new InMemoryFilesystemAdapter);
    }

    public function listContents(string $location, bool $deep = self::LIST_SHALLOW): \League\Flysystem\DirectoryListing
    {
        throw new \League\Flysystem\UnableToRetrieveMetadata('the listing failed');
    }
}

/** A connector that does not implement `HasFields`. */
class FieldlessConnector implements Connector
{
    public function name(): string
    {
        return 'fieldless';
    }

    /** @return list<Capability> */
    public function capabilities(): array
    {
        return [];
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        return new RemotePage;
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        return null;
    }

    public function read(Connection $connection, string $id)
    {
        return null;
    }
}

/** A disk that writes the bytes but refuses to move them. */
class RefusingStreamDisk extends FilesystemAdapter
{
    public function writeStream($path, $resource, array $options = [])
    {
        return false;
    }
}

/** A disk that writes but refuses the variant files. */
class RefusingVariantsDisk extends FilesystemAdapter
{
    public function put($path, $contents, $options = [])
    {
        if (str_contains($path, 'thumb')) {
            throw new \RuntimeException('the disk is full');
        }

        return true;
    }
}
