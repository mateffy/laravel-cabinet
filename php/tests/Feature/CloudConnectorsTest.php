<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Cabinet;
use Cabinet\Connectors\Remote;
use Cabinet\Connectors\RemoteChanges;
use Cabinet\Facades\Cabinet as CabinetFacade;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Queue;
use Illuminate\Support\Facades\URL;
use PHPUnit\Framework\Attributes\Test;

final class CloudConnectorsTest extends TestCase
{
    use HasConnections;

    protected function defineEnvironment($app): void
    {
        parent::defineEnvironment($app);
        $app['config']->set('cabinet.graph.client_id', 'graph-client');
        $app['config']->set('cabinet.graph.client_secret', 'graph-secret');
        $app['config']->set('cabinet.graph.tenant', 'common');
        $app['config']->set('cabinet.dropbox.key', 'dropbox-key');
        $app['config']->set('cabinet.dropbox.secret', 'dropbox-secret');
        $app['config']->set('cabinet.google.client_id', 'google-client');
        $app['config']->set('cabinet.google.client_secret', 'google-secret');
    }

    /** A Graph connection that is signed in. */
    private function graph(string $mount = 'connections/team'): Connection
    {
        return $this->connection($mount, 'graph', [], ['access_token' => 'token', 'refresh_token' => 'refresh', 'expires_at' => time() + 3600], null, null, 'Team');
    }

    /** A Dropbox connection that is signed in. */
    private function dropbox(string $mount = 'connections/dropbox'): Connection
    {
        return $this->connection($mount, 'dropbox', [], ['access_token' => 'token', 'refresh_token' => 'refresh', 'expires_at' => time() + 3600], null, null, 'Dropbox');
    }

    /** A Google Drive connection that is signed in. */
    private function google(string $mount = 'connections/drive'): Connection
    {
        return $this->connection($mount, 'google', [], ['access_token' => 'token', 'refresh_token' => 'refresh', 'expires_at' => time() + 3600], null, null, 'Drive');
    }

    #[Test]
    public function graph_lists_a_mount_through_the_route(): void
    {
        $connection = $this->graph();
        Http::fake([
            'graph.microsoft.com/v1.0/me/drives' => Http::response(['value' => [
                ['id' => 'DRIVE', 'name' => 'OneDrive', 'driveType' => 'personal'],
            ]]),
            'graph.microsoft.com/v1.0/drives/DRIVE/root/children' => Http::response(['value' => [
                ['id' => 'F1', 'name' => 'Campaigns', 'folder' => ['childCount' => 1], 'parentReference' => ['driveId' => 'DRIVE', 'id' => 'ROOT'], 'cTag' => 'c1', 'lastModifiedDateTime' => '2026-12-10T09:00:00Z', 'webUrl' => 'https://acme.sharepoint.com/Campaigns'],
                ['id' => 'F2', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'size' => 123, 'parentReference' => ['driveId' => 'DRIVE', 'id' => 'ROOT'], 'cTag' => 'c2', 'lastModifiedDateTime' => '2026-12-10T10:00:00Z', 'webUrl' => 'https://acme.sharepoint.com/front.jpg'],
            ]]),
        ]);

        // The mount root lists the drives of the account.
        $this->getJson('/cabinet/folders?path=connections/team')->assertOk()
            ->assertJsonPath('folder.kind', 'mount')
            ->assertJsonPath('folders.2.path', 'connections/team/OneDrive')
            ->assertJsonPath('folders.2.name', 'OneDrive')
            ->assertJsonPath('folders.2.kind', 'mount')
            ->assertJsonPath('remote', []);

        // Inside the drive: the folder and the file.
        $this->getJson('/cabinet/folders?path=connections/team/OneDrive')->assertOk()
            ->assertJsonPath('folders.0.path', 'connections/team/OneDrive/Campaigns')
            ->assertJsonPath('remote.0.id', 'DRIVE:F2')
            ->assertJsonPath('remote.0.parent', 'DRIVE:ROOT')
            ->assertJsonPath('remote.0.name', 'front.jpg')
            ->assertJsonPath('remote.0.kind', 'image')
            ->assertJsonPath('remote.0.mime', 'image/jpeg')
            ->assertJsonPath('remote.0.size', 123)
            ->assertJsonPath('remote.0.version', 'c2')
            ->assertJsonPath('remote.0.modified', '2026-12-10T10:00:00Z')
            ->assertJsonPath('remote.0.web_url', 'https://acme.sharepoint.com/front.jpg')
            ->assertJsonPath('remote.0.thumbnail_url', "/cabinet/connections/{$connection->id}/thumbnails/DRIVE%3AF2");
        Http::assertSent(fn ($request) => str_contains($request->url(), '/drives/DRIVE/root/children') && $request->hasHeader('Authorization', 'Bearer token'));
    }

    #[Test]
    public function graph_reads_the_delta_feed_of_each_drive_and_stores_the_cursor(): void
    {
        Queue::fake();
        $connection = $this->graph();
        $this->fakeConnector();

        Http::fake([
            'graph.microsoft.com/v1.0/me/drives' => Http::response(['value' => [['id' => 'DRIVE', 'name' => 'OneDrive']]]),
            'graph.microsoft.com/v1.0/drives/DRIVE/root/delta' => Http::response([
                'value' => [['id' => 'F2', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'parentReference' => ['driveId' => 'DRIVE'], 'cTag' => 'c2']],
                '@odata.deltaLink' => 'https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=two',
            ]),
        ]);

        app(Remote::class)->sync($connection);
        $connection->refresh();
        $this->assertSame('[{"drive":"DRIVE","link":"https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=two"}]', $connection->cursor);

        app(Remote::class)->sync($connection);
        $connection->refresh();
        $this->assertSame('[{"drive":"DRIVE","link":"https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=two"}]', $connection->cursor);
    }

    #[Test]
    public function graph_applies_a_change_to_the_entry(): void
    {
        Queue::fake();
        $connection = $this->graph();
        $bytes = self::png(8, 8);
        Http::fake([
            'graph.microsoft.com/v1.0/drives/DRIVE/items/F2' => Http::response(['id' => 'F2', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'size' => strlen($bytes), 'parentReference' => ['driveId' => 'DRIVE', 'id' => 'F1'], 'cTag' => 'c2']),
            'graph.microsoft.com/v1.0/drives/DRIVE/items/F2/content' => Http::response($bytes, 200, ['Content-Type' => 'image/png']),
            'graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=one' => Http::response([
                'value' => [['id' => 'F2', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'parentReference' => ['driveId' => 'DRIVE'], 'cTag' => 'c2']],
                '@odata.deltaLink' => 'https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=two',
            ]),
        ]);
        $entry = Folder::at('connections/team')->useRemote($connection, 'DRIVE:F2');
        $entry->refresh();
        $this->assertSame('c2', $entry->version);
        $this->assertNull($entry->path);

        $connection->forceFill(['cursor' => '[{"drive":"DRIVE","link":"https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=one"}]'])->save();
        app(Remote::class)->sync($connection);
        $entry->refresh();
        $this->assertSame('c2', $entry->version);
        $this->assertSame('ready', $entry->sync_state);
        $this->assertSame($bytes, \Illuminate\Support\Facades\Storage::disk((string) $entry->disk)->get((string) $entry->path));
    }

    #[Test]
    public function dropbox_lists_stats_reads_and_reads_the_change_feed(): void
    {
        Queue::fake();
        $connection = $this->dropbox();
        Http::fake([
            'api.dropboxapi.com/2/files/list_folder' => Http::response([
                'entries' => [
                    ['.tag' => 'folder', 'id' => 'id:dir', 'name' => 'Campaigns', 'path_display' => '/Campaigns', 'path_lower' => '/campaigns'],
                    ['.tag' => 'file', 'id' => 'id:abc', 'name' => 'front.jpg', 'size' => 123, 'rev' => 'r1', 'server_modified' => '2026-12-10T09:00:00Z', 'path_display' => '/front.jpg', 'path_lower' => '/front.jpg'],
                ],
                'cursor' => 'cursor-a',
                'has_more' => false,
            ]),
            'api.dropboxapi.com/2/files/get_metadata' => Http::response(['.tag' => 'file', 'id' => 'id:abc', 'name' => 'front.jpg', 'size' => 123, 'rev' => 'r1', 'server_modified' => '2026-12-10T09:00:00Z', 'path_lower' => '/front.jpg']),
            'content.dropboxapi.com/2/files/download' => Http::response(self::PDF, 200, ['Content-Type' => 'application/pdf']),
            'content.dropboxapi.com/2/files/get_thumbnail_v2' => Http::response("\x89PNG\r\n\x1a\nthumb", 200, ['Content-Type' => 'image/jpeg']),
            'api.dropboxapi.com/2/files/list_folder/continue' => Http::response([
                'entries' => [['.tag' => 'deleted', 'name' => 'front.jpg', 'path_lower' => '/front.jpg', 'path_display' => '/front.jpg']],
                'cursor' => 'cursor-b',
                'has_more' => false,
            ]),
        ]);

        $listing = app(Remote::class)->listing($connection, $connection->mountPath());
        $this->assertSame(['Campaigns'], array_map(fn (array $folder) => $folder['name'], $listing['folders']));
        $this->assertSame('id:abc', $listing['remote'][0]['id']);
        $this->assertSame('r1', $listing['remote'][0]['version']);
        $this->assertSame('2026-12-10T09:00:00Z', $listing['remote'][0]['modified']);
        $this->assertSame('https://www.dropbox.com/home/front.jpg', $listing['remote'][0]['web_url']);

        $item = $connection->connector()->stat($connection, 'id:abc');
        $this->assertSame('id:abc', $item->id);
        $this->assertSame(self::PDF, stream_get_contents($connection->connector()->read($connection, 'id:abc')));
        $thumbnail = app(Remote::class)->thumbnail($connection, 'id:abc', 128);
        $this->assertSame('image/jpeg', $thumbnail->mime);

        $changes = $connection->connector()->changes($connection, null);
        $this->assertSame('cursor-a', $changes->cursor);
        $this->assertSame('id:abc', $changes->changed[0]->id);
        $changes = $connection->connector()->changes($connection, 'cursor-a');
        $this->assertSame(['id:abc'], $changes->deleted);
        $this->assertSame('cursor-b', $changes->cursor);
    }

    #[Test]
    public function google_lists_stats_reads_and_reads_the_change_feed(): void
    {
        Queue::fake();
        $connection = $this->google();
        Http::fake([
            'www.googleapis.com/drive/v3/files?*' => Http::response([
                'files' => [
                    ['id' => 'folder-1', 'name' => 'Campaigns', 'mimeType' => 'application/vnd.google-apps.folder', 'modifiedTime' => '2026-12-10T09:00:00Z'],
                    ['id' => 'file-1', 'name' => 'front.jpg', 'mimeType' => 'image/jpeg', 'size' => '123', 'version' => '7', 'modifiedTime' => '2026-12-10T10:00:00Z', 'webViewLink' => 'https://drive.google.com/file-1', 'parents' => ['root']],
                ],
                'nextPageToken' => 'page-2',
            ]),
            'www.googleapis.com/drive/v3/files/file-1?*' => Http::response(['id' => 'file-1', 'name' => 'front.jpg', 'mimeType' => 'image/jpeg', 'size' => '123', 'version' => '7', 'parents' => ['root']]),
            'www.googleapis.com/drive/v3/changes/startPageToken' => Http::response(['startPageToken' => 'start-1']),
            'www.googleapis.com/drive/v3/changes?*' => Http::response([
                'changes' => [
                    ['fileId' => 'file-1', 'removed' => true],
                    ['fileId' => 'file-2', 'file' => ['id' => 'file-2', 'name' => 'brief.pdf', 'mimeType' => 'application/pdf', 'size' => '10', 'version' => '3', 'parents' => ['root']]],
                ],
                'newStartPageToken' => 'start-2',
            ]),
        ]);

        $listing = app(Remote::class)->listing($connection, $connection->mountPath());
        $this->assertStringContainsString('pageToken=page-2', (string) $listing['cursor']);
        $this->assertSame('file-1', $listing['remote'][0]['id']);
        $this->assertSame('7', $listing['remote'][0]['version']);

        $item = $connection->connector()->stat($connection, 'file-1');
        $this->assertSame('file-1', $item->id);
        $this->assertSame(123, $item->size);

        $changes = $connection->connector()->changes($connection, null);
        $this->assertSame(['file-1'], $changes->deleted);
        $this->assertSame('file-2', $changes->changed[0]->id);
        $this->assertSame('start-2', $changes->cursor);
    }

    #[Test]
    public function a_google_native_file_reports_and_reads_its_export(): void
    {
        $connection = $this->google();
        Http::fake([
            'www.googleapis.com/drive/v3/files/doc-1?*' => Http::response(['id' => 'doc-1', 'name' => 'Brief', 'mimeType' => 'application/vnd.google-apps.document', 'version' => '2', 'parents' => ['root']]),
            'www.googleapis.com/drive/v3/files/doc-1/export?*' => Http::response(self::PDF, 200, ['Content-Type' => 'application/pdf']),
            'www.googleapis.com/drive/v3/files/draw-1?*' => Http::response(['id' => 'draw-1', 'name' => 'Sketch', 'mimeType' => 'application/vnd.google-apps.drawing', 'version' => '1', 'parents' => ['root']]),
            'www.googleapis.com/drive/v3/files/draw-1/export?*' => Http::response("\x89PNG", 200, ['Content-Type' => 'image/png']),
        ]);

        // A Google-native file has no bytes: the item reports the exported form, so the kind check
        // of the copy sees the bytes that arrive. As the Rust crate does.
        $document = $connection->connector()->stat($connection, 'doc-1');
        $this->assertSame('application/pdf', $document->mime);
        $this->assertSame(Kind::Pdf, $document->kind);
        $this->assertSame(self::PDF, stream_get_contents($connection->connector()->read($connection, 'doc-1')));

        $drawing = $connection->connector()->stat($connection, 'draw-1');
        $this->assertSame('image/png', $drawing->mime);
        $this->assertSame(Kind::Image, $drawing->kind);
        $this->assertSame("\x89PNG", stream_get_contents($connection->connector()->read($connection, 'draw-1')));
    }

    #[Test]
    public function an_expired_token_is_refreshed_and_stored(): void
    {
        $connection = $this->connection('connections/team', 'graph', [], ['access_token' => 'old', 'refresh_token' => 'refresh', 'expires_at' => time() - 10]);
        Http::fake([
            'login.microsoftonline.com/common/oauth2/v2.0/token' => Http::response(['access_token' => 'new', 'expires_in' => 3600]),
            'graph.microsoft.com/v1.0/me/drives' => Http::response(['value' => []]),
        ]);

        app(Remote::class)->listing($connection, $connection->mountPath());

        $connection->refresh();
        $credentials = $connection->credentials();
        $this->assertSame('new', $credentials['access_token']);
        $this->assertSame('refresh', $credentials['refresh_token']);
        $this->assertGreaterThan(time(), $credentials['expires_at']);
        Http::assertSent(fn ($request) => $request->url() === 'https://login.microsoftonline.com/common/oauth2/v2.0/token' && $request['grant_type'] === 'refresh_token');
        Http::assertSent(fn ($request) => $request->hasHeader('Authorization', 'Bearer new'));
    }

    #[Test]
    public function the_connect_route_redirects_to_the_provider_with_a_signed_state(): void
    {
        $response = $this->get('/cabinet/connections/connect/graph?name=Marketing&mount=connections/marketing')->assertRedirect();
        $location = (string) $response->headers->get('Location');
        $this->assertStringStartsWith('https://login.microsoftonline.com/common/oauth2/v2.0/authorize?', $location);
        parse_str((string) parse_url($location, PHP_URL_QUERY), $query);
        $this->assertSame('graph-client', $query['client_id']);
        $this->assertSame('offline_access Files.Read.All Sites.Read.All', $query['scope']);
        $this->assertStringContainsString('/cabinet/connections/callback/graph', $query['redirect_uri']);
        $this->assertStringContainsString('signature=', $query['state']);
        $this->assertStringContainsString('mount=connections%2Fmarketing', $query['state']);
    }

    #[Test]
    public function the_callback_stores_the_connection_and_redirects(): void
    {
        config(['cabinet.connected_url' => '/done']);
        $state = URL::temporarySignedRoute('cabinet.connections.callback', now()->addMinutes(10), [
            'connector' => 'graph',
            'name' => 'Marketing',
            'mount' => 'connections/marketing',
        ]);
        Http::fake(['login.microsoftonline.com/common/oauth2/v2.0/token' => Http::response(['access_token' => 'at', 'refresh_token' => 'rt', 'expires_in' => 3600])]);

        $this->get('/cabinet/connections/callback/graph?code=abc&state='.urlencode($state))->assertRedirect('/done');

        $connection = Connection::query()->firstOrFail();
        $this->assertSame('graph', $connection->connector);
        $this->assertSame('Marketing', $connection->name);
        $this->assertSame('connections/marketing', $connection->mount);
        $this->assertSame('active', $connection->state);
        $this->assertSame('at', $connection->credentials()['access_token']);
        $this->assertSame('rt', $connection->credentials()['refresh_token']);
    }

    #[Test]
    public function the_callback_refuses_an_expired_or_forged_state(): void
    {
        $this->get('/cabinet/connections/callback/graph?code=abc&state=nonsense')->assertForbidden();
        $state = URL::temporarySignedRoute('cabinet.connections.callback', now()->subMinute(), ['connector' => 'graph', 'name' => 'x', 'mount' => 'connections/x']);
        $this->get('/cabinet/connections/callback/graph?code=abc&state='.urlencode($state))->assertForbidden();
        $this->assertDatabaseCount('cabinet_connections', 0);
    }

    #[Test]
    public function the_callback_of_a_mount_that_is_taken_is_a_conflict(): void
    {
        $this->connection('connections/marketing', 'graph');
        $state = URL::temporarySignedRoute('cabinet.connections.callback', now()->addMinutes(10), [
            'connector' => 'graph',
            'name' => 'Marketing',
            'mount' => 'connections/marketing',
        ]);
        Http::fake(['login.microsoftonline.com/common/oauth2/v2.0/token' => Http::response(['access_token' => 'at', 'expires_in' => 3600])]);

        $this->get('/cabinet/connections/callback/graph?code=abc&state='.urlencode($state))->assertStatus(409);
        $this->assertDatabaseCount('cabinet_connections', 1);
    }

    #[Test]
    public function the_connect_route_needs_a_mount_and_defaults_the_name(): void
    {
        $this->get('/cabinet/connections/connect/graph')->assertStatus(422)
            ->assertExactJson(['message' => 'give the connection a mount']);

        $response = $this->get('/cabinet/connections/connect/graph?mount=connections/team')->assertRedirect();
        parse_str((string) parse_url((string) $response->headers->get('Location'), PHP_URL_QUERY), $query);
        parse_str((string) parse_url((string) $query['state'], PHP_URL_QUERY), $state);
        $this->assertSame('Microsoft 365', $state['name']);
    }

    #[Test]
    public function the_callback_handles_provider_errors_and_missing_parameters(): void
    {
        $this->get('/cabinet/connections/callback/graph?error=access_denied&error_description=no')->assertStatus(422)
            ->assertExactJson(['message' => 'the provider refused: no']);
        $this->get('/cabinet/connections/callback/graph')->assertStatus(422)
            ->assertExactJson(['message' => 'the callback has no state']);
        $state = URL::temporarySignedRoute('cabinet.connections.callback', now()->addMinutes(10), ['connector' => 'graph', 'name' => 'x', 'mount' => 'connections/x']);
        $this->get('/cabinet/connections/callback/graph?state='.urlencode($state))->assertStatus(422)
            ->assertExactJson(['message' => 'the callback has no code']);
        $this->assertDatabaseCount('cabinet_connections', 0);
    }

    #[Test]
    public function an_oauth_connector_is_connected_through_the_connect_route(): void
    {
        $this->postJson('/cabinet/connections', ['connector' => 'graph', 'name' => 'Team', 'mount' => 'connections/team'])
            ->assertStatus(422)
            ->assertExactJson(['message' => 'connect `graph` through `/connections/connect/graph`']);
    }

    #[Test]
    public function a_connector_without_oauth_cannot_connect(): void
    {
        $this->get('/cabinet/connections/connect/sftp?name=Files&mount=connections/files')
            ->assertStatus(422)->assertExactJson(['message' => 'the connector `sftp` does not use OAuth']);
        $this->get('/cabinet/connections/connect/nope?name=Files&mount=connections/files')->assertStatus(422);
    }

    #[Test]
    public function the_connector_reports_the_capabilities_of_the_built_ins(): void
    {
        $connectors = collect($this->getJson('/cabinet/connectors')->json())->keyBy('name');
        $this->assertSame(['thumbnails', 'changes', 'feeds', 'search', 'oauth'], $connectors['graph']['capabilities']);
        $this->assertSame(['thumbnails', 'changes', 'oauth'], $connectors['dropbox']['capabilities']);
        $this->assertSame([], $connectors['s3']['capabilities']);
        $this->assertSame('Dropbox', $connectors['dropbox']['label']);
    }
}
