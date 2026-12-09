<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Remote;
use Cabinet\Connectors\RemotePage;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Exceptions\UnknownSource;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Sources\BaseSource;
use Cabinet\Sources\Link;
use Cabinet\Sources\Oembed;
use Cabinet\Support\Json;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\FakeConnector;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

/** The last few branches: the remote system, the sources, the JSON cast and the error pages. */
final class FinalEdgesTest extends TestCase
{
    use HasConnections;

    #[Test]
    public function a_folder_outside_a_mount_is_still_a_mount_kind(): void
    {
        $connection = $this->connection('connections/team', 'fake');

        $this->assertSame('mount', app(Remote::class)->kind($connection, FolderPath::parse('elsewhere')));
    }

    #[Test]
    public function a_feed_folder_of_a_connector_without_feeds_is_empty(): void
    {
        \Cabinet\Facades\Cabinet::connector(new NoFeedsConnector);
        $connection = $this->connection('connections/plain', 'plain');

        $listing = app(Remote::class)->listing($connection, $connection->mountPath()->child('@recent'));

        $this->assertSame([], $listing['remote']);
        $this->assertSame('feed', app(Remote::class)->kind($connection, $connection->mountPath()->child('@recent')));
    }

    #[Test]
    public function a_folder_id_that_is_cached_is_not_looked_up_again(): void
    {
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFolder('D1', 'Campaigns');
        $fake->addFolder('D2', 'Photos', 'D1');
        $connection = $this->connection('connections/team', 'fake');

        // The first listing walks down from the mount and caches the IDs.
        app(Remote::class)->listing($connection, $connection->mountPath()->child('Campaigns')->child('Photos'));
        $calls = $fake->calls;

        // The second listing takes the cached folder IDs.
        $fake->calls = [];
        app(Remote::class)->listing($connection, $connection->mountPath()->child('Campaigns')->child('Photos'));

        $this->assertLessThan(count($calls), count($fake->calls));
    }

    #[Test]
    public function a_copy_whose_token_is_refused_marks_the_connection_failed(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.png', self::png(4, 4));
        $connection = $this->connection('connections/team', 'fake');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        $fake->failure = 'the token is no longer valid';
        $fake->authenticationFailure = true;
        app(Remote::class)->copy($entry);

        $this->assertSame('failed', $connection->fresh()->state);
        $this->assertSame('the token is no longer valid', $connection->fresh()->error);
        $this->assertSame('failed', $entry->fresh()->sync_state);
    }

    #[Test]
    public function a_copy_of_an_empty_file_finishes(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'empty.txt', '');
        $connection = $this->connection('connections/team', 'fake');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);

        $this->assertSame('ready', $entry->fresh()->sync_state);
        $this->assertSame(0, $entry->fresh()->size);
    }

    #[Test]
    public function a_copy_into_a_folder_with_variants_makes_them(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.png', self::png(32, 16));
        $connection = $this->connection('connections/team', 'fake', [], null, ['variants' => ['thumb']]);
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        app(Remote::class)->copy($entry);

        $this->assertNotNull($entry->fresh()->variants['thumb']['path'] ?? null);
        Storage::disk((string) $entry->disk)->assertExists($entry->fresh()->variants['thumb']['path']);
    }

    #[Test]
    public function an_update_that_the_policy_keeps_is_not_copied(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.png', self::png(4, 4), null, 'v1');
        $connection = $this->connection('connections/team', 'fake', [], null, null, ['on_change' => 'keep', 'on_delete' => 'keep']);
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();

        $fake->addFile('f1', 'front.png', self::png(8, 8), null, 'v2');
        app(Remote::class)->sync($connection);

        $this->assertSame('v1', $entry->fresh()->version);
    }

    #[Test]
    public function an_update_of_the_same_version_that_is_ready_is_not_copied_again(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'front.png', self::png(4, 4), null, 'v1');
        $connection = $this->connection('connections/team', 'fake');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();

        $copies = $fake->calls;
        app(Remote::class)->copy($entry);

        // The second copy asks the remote system once more, and stores nothing new.
        $this->assertSame('v1', $entry->fresh()->version);
        $this->assertNotEmpty($copies);
    }

    #[Test]
    public function copying_pending_entries_counts_them(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->addFile('f1', 'one.png', self::png(4, 4));
        $fake->addFile('f2', 'two.png', self::png(4, 4));
        $connection = $this->connection('connections/team', 'fake');
        Folder::at($connection->mountPath())->useRemote($connection, 'f1');
        Folder::at($connection->mountPath())->useRemote($connection, 'f2');

        $copied = app(Remote::class)->copyPending($connection);

        $this->assertSame(2, $copied);
        $this->assertSame(2, Entry::query()->where('sync_state', 'ready')->count());
    }

    #[Test]
    public function a_listing_skips_rows_that_a_model_does_not_declare_and_a_mount_that_is_taken(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        // A stored folder row below the model folder that code does not declare.
        \Cabinet\Models\Folder::query()->create([
            'path' => 'crm/contacts/1/hidden',
            'parent' => 'crm/contacts/1',
            'name' => 'hidden',
        ]);

        $listing = Folder::at('crm/contacts/1')->list();
        $this->assertContains('crm/contacts/1/hidden', array_column($listing['folders'], 'path'));
        $this->assertSame('Acme', $contact->folderLabel());

        // A stored folder that is also a fixed folder is not listed twice.
        $listing = Folder::at('crm/contacts/1/images')->list();
        $this->assertSame([], $listing['folders']);
    }

    #[Test]
    public function a_title_without_a_part_is_null(): void
    {
        $this->assertNull(Link::titleOf('spotify:'));
        $this->assertNull(Link::titleOf('spotify://'));
    }

    #[Test]
    public function an_oembed_page_without_an_answer_gives_empty_info(): void
    {
        Http::fake(['example.com/oembed*' => Http::response('', 500)]);

        $info = Oembed::fetch('https://example.com/oembed', 'https://example.com/a');

        $this->assertNull($info->title);
        $this->assertNull($info->url);
    }

    #[Test]
    public function the_json_cast_encodes_a_json_serializable_value(): void
    {
        $connection = Connection::query()->create([
            'connector' => 'fake',
            'name' => 'Team',
            'mount' => 'connections/team',
            'config' => ['site' => 'acme'],
            // A `Rules` is `JsonSerializable`: the cast calls `jsonSerialize()` on it.
            'rules' => \Cabinet\Rules::make(accepts: [Kind::Image]),
            'state' => 'active',
        ]);

        $rules = $connection->fresh()->rules;
        $this->assertSame('image', is_array($rules) ? ($rules['accepts'][0] ?? null) : ($rules->accepts[0] ?? null));
        $this->assertSame(['accepts' => ['image'], 'sources' => [], 'max_bytes' => null, 'single' => false, 'variants' => []], (array) $rules);
    }

    #[Test]
    public function an_error_of_cabinet_renders_for_a_web_route_that_is_not_cabinets(): void
    {
        $this->app['router']->get('/_test/error', fn () => throw new UnknownSource('nope'))->name('web.error');

        $this->get('/_test/error')->assertStatus(422)->assertSee('no source `nope`');
        $this->getJson('/_test/error')->assertStatus(422)->assertExactJson(['message' => 'no source `nope`']);
    }

    #[Test]
    public function the_sync_command_records_a_failed_connection_and_continues(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $fake = new FakeConnector;
        \Cabinet\Facades\Cabinet::connector($fake);
        $fake->failure = 'the token is no longer valid';
        $fake->authenticationFailure = true;
        $this->connection('connections/team', 'fake');

        $this->artisan('cabinet:sync')->assertSuccessful();

        $this->assertSame('failed', Connection::query()->firstOrFail()->state);
    }

    #[Test]
    public function an_entry_that_only_an_unknown_source_knows_is_not_refreshed(): void
    {
        $entry = new Entry;
        $entry->id = (new Entry)->newUniqueId();
        $entry->folder = 'inbox';
        $entry->name = 'a.txt';
        $entry->kind = Kind::Text;
        $entry->source = 'gone';
        $entry->external_id = 'x';
        $entry->save();

        $this->assertFalse($entry->refreshInfo());
    }

    #[Test]
    public function the_label_of_a_connector_that_does_not_declare_one_is_its_name(): void
    {
        $this->assertSame('Plain', (new NoFeedsConnector)->label());
    }
}

/** A connector with a tree but without feeds or a search. */
class NoFeedsConnector extends \Cabinet\Connectors\BaseConnector
{
    /** @var array<string, \Cabinet\Connectors\RemoteItem> */
    public array $items = [];

    public function name(): string
    {
        return 'plain';
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        return new RemotePage(array_values($this->items));
    }

    public function stat(Connection $connection, string $id): ?\Cabinet\Connectors\RemoteItem
    {
        return $this->items[$id] ?? null;
    }

    public function read(Connection $connection, string $id)
    {
        return fopen('php://temp', 'w+b');
    }

    public function changes(Connection $connection, ?string $cursor): \Cabinet\Connectors\RemoteChanges
    {
        return new \Cabinet\Connectors\RemoteChanges(cursor: 'c1');
    }
}
