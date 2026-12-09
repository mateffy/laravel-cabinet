<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Remote;
use Cabinet\Facades\Cabinet;
use Cabinet\Folder;
use Cabinet\Jobs\SyncConnection;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Queue;
use PHPUnit\Framework\Attributes\Test;

final class ConnectionsTest extends TestCase
{
    use HasConnections;

    #[Test]
    public function it_lists_the_connectors_of_the_connect_form(): void
    {
        $response = $this->getJson('/cabinet/connectors')->assertOk();
        $this->assertCount(7, $response->json());
        $response->assertJsonPath('0.name', 'graph')
            ->assertJsonPath('0.label', 'Microsoft 365')
            ->assertJsonPath('0.oauth', true)
            ->assertJsonPath('0.config', [])
            ->assertJsonPath('0.credentials', [])
            ->assertJsonPath('0.capabilities', ['thumbnails', 'changes', 'feeds', 'search', 'oauth'])
            ->assertJsonPath('3.name', 'sftp')
            ->assertJsonPath('3.oauth', false)
            ->assertJsonPath('3.config.0', ['name' => 'host', 'label' => 'Host', 'type' => 'text', 'required' => true])
            ->assertJsonPath('3.config.1', ['name' => 'port', 'label' => 'Port', 'type' => 'number', 'required' => false])
            ->assertJsonPath('3.credentials.1', ['name' => 'private_key', 'label' => 'Private key', 'type' => 'textarea', 'required' => false]);
    }

    #[Test]
    public function a_connector_can_be_replaced_by_name(): void
    {
        Cabinet::connector(new \Cabinet\Connectors\Dropbox);

        $names = array_column($this->getJson('/cabinet/connectors')->json(), 'name');
        $this->assertSame(['graph', 'google', 'dropbox', 'sftp', 'ftp', 'webdav', 's3'], $names);
    }

    #[Test]
    public function it_creates_lists_changes_and_removes_a_connection(): void
    {
        Queue::fake();
        $created = $this->postJson('/cabinet/connections', [
            'connector' => 'sftp',
            'name' => 'Files',
            'mount' => 'connections/files',
            'config' => ['host' => 'files.example', 'port' => 22, 'username' => 'me'],
            'credentials' => ['password' => 'secret'],
        ])->assertCreated()
            ->assertJsonPath('connector', 'sftp')
            ->assertJsonPath('name', 'Files')
            ->assertJsonPath('mount', 'connections/files')
            ->assertJsonPath('state', 'active')
            ->assertJsonPath('error', null)
            ->assertJsonPath('synced_at', null)
            ->assertJsonPath('policy', ['on_change' => 'update', 'on_delete' => 'keep'])
            ->assertJsonPath('rules', null)
            ->assertJsonPath('capabilities', []);
        $id = $created->json('id');

        $stored = Connection::query()->findOrFail($id);
        $this->assertStringStartsWith('cabinet1:', (string) $stored->credentials);
        $this->assertSame(['password' => 'secret'], $stored->credentials());

        $this->getJson('/cabinet/connections')->assertOk()->assertJsonCount(1)->assertJsonMissing(['credentials' => 'secret']);
        $this->patchJson("/cabinet/connections/{$id}", [
            'name' => 'Files 2',
            'policy' => ['on_change' => 'keep'],
            'rules' => ['accepts' => ['pdf'], 'max_bytes' => 1048576],
        ])->assertOk()
            ->assertJsonPath('name', 'Files 2')
            ->assertJsonPath('policy.on_change', 'keep')
            ->assertJsonPath('policy.on_delete', 'keep')
            ->assertJsonPath('rules.accepts', ['pdf']);
        $this->patchJson("/cabinet/connections/{$id}", ['policy' => ['on_delete' => 'delete']])->assertOk()
            ->assertJsonPath('policy.on_change', 'update')
            ->assertJsonPath('policy.on_delete', 'delete');

        $this->postJson("/cabinet/connections/{$id}/sync")->assertStatus(202);
        Queue::assertPushed(SyncConnection::class, fn (SyncConnection $job) => $job->model->id === $id);

        $this->deleteJson("/cabinet/connections/{$id}", ['delete_entries' => false])->assertNoContent();
        $this->assertDatabaseCount('cabinet_connections', 0);
    }

    #[Test]
    public function the_connect_form_errors_use_the_keys_of_the_react_package(): void
    {
        $this->postJson('/cabinet/connections', ['connector' => 'nope', 'name' => 'x', 'mount' => 'connections/x'])
            ->assertUnprocessable()->assertExactJson(['message' => 'no connector `nope`']);
        $this->postJson('/cabinet/connections', ['connector' => 'sftp', 'name' => 'x', 'mount' => 'connections/x', 'config' => [], 'credentials' => []])
            ->assertUnprocessable()->assertJsonValidationErrors(['config.host', 'config.username']);
        $this->postJson('/cabinet/connections', ['connector' => 'webdav', 'name' => 'x', 'mount' => 'connections/x', 'config' => ['url' => 'https://dav.example', 'username' => 'me']])
            ->assertUnprocessable()->assertJsonValidationErrors('credentials.password');

        $this->connection('connections/taken', 'sftp', ['host' => 'a', 'username' => 'b'], ['password' => 'c']);
        $this->postJson('/cabinet/connections', ['connector' => 'sftp', 'name' => 'x', 'mount' => 'connections/taken', 'config' => ['host' => 'a', 'username' => 'b']])
            ->assertStatus(409)->assertExactJson(['message' => 'a connection is at `connections/taken` already']);
    }

    #[Test]
    public function deleting_a_connection_detaches_its_entries(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4), null, 'v1');
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');
        app(Remote::class)->copy($entry);
        $entry->refresh();
        $this->assertSame('ready', $entry->sync_state);

        $this->deleteJson("/cabinet/connections/{$connection->id}", ['delete_entries' => false])->assertNoContent();
        $entry->refresh();
        $this->assertNull($entry->connection_id);
        $this->assertNull($entry->external_id);
        $this->assertNull($entry->sync_state);
        $this->assertSame('disk', $entry->source);
        $this->assertNotNull($entry->path);
    }

    #[Test]
    public function deleting_a_connection_can_delete_its_entries(): void
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFile('f1', 'front.png', self::png(4, 4), null, 'v1');
        $connection = $this->connection('connections/marketing', 'fake');
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f1');

        $this->deleteJson("/cabinet/connections/{$connection->id}", ['delete_entries' => true])->assertNoContent();
        $this->assertDatabaseMissing('cabinet_entries', ['id' => $entry->id]);
    }
}
