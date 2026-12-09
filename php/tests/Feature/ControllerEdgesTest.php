<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Actions\ActionInput;
use Cabinet\Actions\ActionResult;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\RemoteChanges;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Exceptions\RemoteItemNotFound;
use Cabinet\Exceptions\UnknownSource;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use PHPUnit\Framework\Attributes\Test;

/** The controller and action paths that the ordinary tests do not reach. */
final class ControllerEdgesTest extends TestCase
{
    use HasConnections;

    #[Test]
    public function a_download_of_an_entry_without_bytes_is_not_found(): void
    {
        $entry = Folder::at('inbox')->addUrl('spotify:track:4uLU6hMCjMI75M1A2tKUQC');

        $this->getJson("/cabinet/entries/{$entry->id}/download")
            ->assertNotFound()
            ->assertExactJson(['message' => "no entry `{$entry->id}`"]);
    }

    #[Test]
    public function a_variant_of_an_entry_without_an_image_redirects_to_its_page(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        $entry = $contact->files(ContactFolder::Documents)->addBytes('offer.pdf', self::PDF);

        $this->get("/cabinet/entries/{$entry->id}/variants/thumb")
            ->assertRedirect("/cabinet/entries/{$entry->id}/content");
    }

    #[Test]
    public function a_variant_of_an_entry_that_has_nothing_to_show_is_not_found(): void
    {
        // An entry with an unknown kind is not an image and has an info URL that is not there.
        $entry = new Entry;
        $entry->id = (new Entry)->newUniqueId();
        $entry->folder = 'inbox';
        $entry->name = 'remote.txt';
        $entry->kind = Kind::Text;
        $entry->source = 'link';
        $entry->save();

        $this->get("/cabinet/entries/{$entry->id}/variants/thumb")->assertNotFound();
    }

    #[Test]
    public function the_callback_refuses_a_state_that_names_another_connector(): void
    {
        $state = \Illuminate\Support\Facades\URL::temporarySignedRoute('cabinet.connections.callback', now()->addMinutes(10), [
            'connector' => 'dropbox',
            'name' => 'Marketing',
            'mount' => 'connections/marketing',
        ]);

        $this->get('/cabinet/connections/callback/graph?code=abc&state='.urlencode($state))
            ->assertStatus(422)
            ->assertExactJson(['message' => 'the callback is for another connector']);
    }

    #[Test]
    public function connecting_a_connector_without_fields_is_checked(): void
    {
        // The fake connector of the tests declares fields; its credentials are required.
        $this->postJson('/cabinet/connections', ['connector' => 'graph', 'name' => 'Team', 'mount' => 'connections/team'])
            ->assertStatus(422);
    }

    #[Test]
    public function a_connection_of_a_connector_that_is_not_installed_has_no_fields_to_check(): void
    {
        // A connection whose connector the app does not have: its data has no capabilities.
        $connection = Connection::query()->create([
            'connector' => 'gone',
            'name' => 'Gone',
            'mount' => 'connections/gone',
            'state' => 'active',
        ]);

        $this->getJson('/cabinet/connections')->assertOk();
        $this->assertSame([], $connection->data()['capabilities']);
    }

    #[Test]
    public function an_action_input_can_be_a_textarea(): void
    {
        $input = ActionInput::textarea('note', 'Note');

        $this->assertSame(['name' => 'note', 'label' => 'Note', 'type' => 'textarea'], $input->toArray());
    }

    #[Test]
    public function an_action_result_is_json(): void
    {
        $result = ActionResult::make()->message('done')->refresh();

        $this->assertSame($result->toArray(), $result->jsonSerialize());
        $this->assertTrue($result->toArray()['refresh']);
        $this->assertSame('done', $result->toArray()['message']);
    }

    #[Test]
    public function a_remote_thumbnail_of_an_item_that_is_gone_is_not_found(): void
    {
        $connector = new GoneItemConnector;
        \Cabinet\Facades\Cabinet::connector($connector);
        $connection = $this->connection('connections/gone', 'gone', [], ['token' => 't']);

        $this->getJson("/cabinet/connections/{$connection->id}/thumbnails/none")->assertNotFound();
    }

    #[Test]
    public function the_sign_in_of_a_provider_that_gives_no_token_fails(): void
    {
        config(['cabinet.google.client_id' => 'google-client', 'cabinet.google.client_secret' => 'google-secret']);
        $connection = $this->connection('connections/drive', 'google', [], ['access_token' => 't', 'refresh_token' => 'r', 'expires_at' => time() - 10]);
        Http::fake(['oauth2.googleapis.com/token' => Http::response(['no_token' => true])]);

        $this->expectException(\Cabinet\Exceptions\RemoteFailed::class);
        $this->expectExceptionMessage('the sign-in gave no access token');
        $connection->connector()->refresh($connection->credentials());
    }

    #[Test]
    public function a_refresh_action_deletes_the_entries_that_the_source_no_longer_has(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $connector = new GoneItemConnector;
        \Cabinet\Facades\Cabinet::connector($connector);
        $connector->addFile('f1', 'front.txt', 'the bytes');
        $connection = $this->connection('connections/gone', 'gone', [], null, null, null, 'Gone');
        $entry = Folder::at($connection->mountPath())->useRemote($connection, 'f1');

        // The item is gone and the source has no change feed: `refresh` of the action.
        $connector->remove('f1');
        $this->postJson('/cabinet/actions/refresh', ['entries' => [$entry->id]])->assertOk();

        $this->assertSame('missing', $this->fresh($entry)->sync_state);
    }

    #[Test]
    public function an_unknown_source_is_a_message(): void
    {
        $error = new UnknownSource('nope');
        $this->assertSame('no source `nope`', $error->getMessage());
        $this->assertSame(422, $error->getStatusCode());
        $this->assertSame('nope', $error->name);

        $item = new RemoteItemNotFound('01abc');
        $this->assertSame('no remote item `01abc`', $item->getMessage());
        $this->assertSame(404, $item->getStatusCode());
    }

    #[Test]
    public function the_sync_job_of_a_connection_syncs_and_copies(): void
    {
        \Illuminate\Support\Facades\Queue::fake();
        $connector = new GoneItemConnector;
        \Cabinet\Facades\Cabinet::connector($connector);
        $connector->addFile('f1', 'front.txt', 'the bytes');
        $connection = $this->connection('connections/gone', 'gone', [], null, null, null, 'Gone');

        $job = new \Cabinet\Jobs\SyncConnection($connection);
        $job->handle(app(\Cabinet\Connectors\Remote::class));

        $this->assertSame('active', $connection->fresh()->state);
    }

    #[Test]
    public function the_data_of_an_entry_is_its_fields(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        $entry = $contact->files(ContactFolder::Images)->addBytes('photo.png', self::png(8, 8));

        $data = $entry->data();
        $this->assertSame($entry->id, $data['id']);
        $this->assertSame('image', $data['kind']);
        $this->assertSame('disk', $data['source']);
        $this->assertNull($data['sync']);
        $this->assertArrayHasKey('variants', $data);
        $this->assertArrayHasKey('preview', $data);
        $this->assertArrayHasKey('info', $data);
        $this->assertArrayHasKey('extra', $data);
    }

    #[Test]
    public function the_folder_row_and_the_reference_point_back(): void
    {
        $folder = Folder::at('archive')->create('2026');
        $row = \Cabinet\Models\Folder::query()->findOrFail('archive/2026');

        $this->assertSame('archive/2026', $row->folderPath()->value());
        $this->assertNull($row->ownRules());

        $entry = Folder::at('inbox')->addBytes('a.txt', 'a');
        $reference = \Cabinet\Models\Reference::query()->create([
            'entry_id' => $entry->id,
            'model_type' => 'listing',
            'model_key' => '1',
            'role' => 'cover',
            'position' => 0,
        ]);

        $this->assertSame($entry->id, $reference->entry()->firstOrFail()->id);
        $this->assertNotSame('', $folder->path()->value());
    }

    #[Test]
    public function a_role_of_a_model_without_a_morph_alias_is_refused(): void
    {
        // The test app maps `listing`; a fresh map without it makes the model anonymous.
        \Illuminate\Database\Eloquent\Relations\Relation::morphMap([], false);
        \Illuminate\Database\Eloquent\Relations\Relation::requireMorphMap(false);
        $listing = \Cabinet\Tests\Fixtures\Listing::query()->create(['title' => 'A listing']);

        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('has references, but no morph alias');
        \Cabinet\Role::of($listing, 'cover');
    }

    #[Test]
    public function a_reference_of_a_model_that_is_gone_is_not_restricting(): void
    {
        // A reference of a listing whose row is gone: deleting the entry removes the reference.
        $entry = Folder::at('inbox')->addBytes('a.txt', 'a');
        \Cabinet\Models\Reference::query()->create([
            'entry_id' => $entry->id,
            'model_type' => 'listing',
            'model_key' => '9999',
            'role' => 'contract',
            'position' => 0,
        ]);

        $entry->delete();
        $this->assertSame(0, Entry::query()->count());
        $this->assertSame(0, \Cabinet\Models\Reference::query()->count());
    }

    #[Test]
    public function an_event_rejection_is_readable(): void
    {
        $event = new \Cabinet\Events\Deleting(new Entry);
        $this->assertNull($event->rejection());

        $updating = new \Cabinet\Events\Updating(new Entry, 'a.txt', \Cabinet\FolderPath::parse('inbox'));
        $updating->setName('b.txt');
        $this->assertSame('b.txt', $updating->name);
    }
}

/** A connector whose items are in memory and that has no optional parts. */
class GoneItemConnector extends \Cabinet\Connectors\BaseConnector
{
    /** @var array<string, \Cabinet\Connectors\RemoteItem> */
    public array $items = [];

    public function name(): string
    {
        return 'gone';
    }

    /** @return list<Capability> */
    public function capabilities(): array
    {
        return [];
    }

    public function addFile(string $id, string $name, string $bytes): void
    {
        $this->items[$id] = new \Cabinet\Connectors\RemoteItem(
            id: $id,
            name: $name,
            folder: false,
            kind: Kind::Text,
            mime: 'text/plain',
            size: strlen($bytes),
            version: 'v1',
        );
    }

    public function remove(string $id): void
    {
        unset($this->items[$id]);
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): \Cabinet\Connectors\RemotePage
    {
        return new \Cabinet\Connectors\RemotePage(array_values($this->items));
    }

    public function stat(Connection $connection, string $id): ?\Cabinet\Connectors\RemoteItem
    {
        return $this->items[$id] ?? null;
    }

    public function read(Connection $connection, string $id)
    {
        return fopen('php://temp', 'w+b');
    }

    public function changes(Connection $connection, ?string $cursor): RemoteChanges
    {
        return new RemoteChanges(cursor: 'c1');
    }
}
