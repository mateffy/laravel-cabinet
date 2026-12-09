<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Remote;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Http;
use PHPUnit\Framework\Attributes\Test;

/** The paths of the cloud connectors that the main connector tests do not reach. */
final class ConnectorEdgesTest extends TestCase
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

    private function google(): Connection
    {
        return $this->connection('connections/drive', 'google', [], ['access_token' => 'token', 'refresh_token' => 'refresh', 'expires_at' => time() + 3600], null, null, 'Drive');
    }

    private function graph(): Connection
    {
        return $this->connection('connections/team', 'graph', [], ['access_token' => 'token', 'refresh_token' => 'refresh', 'expires_at' => time() + 3600], null, null, 'Team');
    }

    private function dropbox(): Connection
    {
        return $this->connection('connections/dropbox', 'dropbox', [], ['access_token' => 'token', 'refresh_token' => 'refresh', 'expires_at' => time() + 3600], null, null, 'Dropbox');
    }

    #[Test]
    public function google_answers_its_feeds(): void
    {
        $connection = $this->google();
        Http::fake(['www.googleapis.com/drive/v3/files?*' => Http::response(['files' => [
            ['id' => 'file-1', 'name' => 'front.jpg', 'mimeType' => 'image/jpeg', 'size' => '123', 'version' => '7', 'parents' => ['root']],
        ]])]);

        // The mount root lists the two feed folders.
        $listing = app(Remote::class)->listing($connection, $connection->mountPath());
        $this->assertSame(['@recent', '@shared'], array_map(fn (array $folder) => $folder['name'], $listing['folders']));
        $this->assertSame(['Recent', 'Shared'], array_map(fn (array $folder) => $folder['label'], $listing['folders']));
        $this->assertSame(['feed', 'feed'], array_map(fn (array $folder) => $folder['kind'], $listing['folders']));

        // The recent feed orders by modification time; the shared feed uses the shared query.
        $this->assertSame('file-1', app(Remote::class)->listing($connection, $connection->mountPath()->child('@recent'))['remote'][0]['id']);
        Http::assertSent(fn ($request) => str_contains(urldecode($request->url()), 'orderBy=')
            && str_contains(urldecode($request->url()), 'modifiedTime desc'));
        app(Remote::class)->listing($connection, $connection->mountPath()->child('@shared'));
        Http::assertSent(fn ($request) => str_contains(urldecode($request->url()), 'sharedWithMe=true'));
        $this->assertSame('feed', app(Remote::class)->kind($connection, $connection->mountPath()->child('@recent')));

        // Below a feed there is nothing.
        $this->expectException(FolderNotFound::class);
        app(Remote::class)->listing($connection, $connection->mountPath()->child('@recent')->child('x'));
    }

    #[Test]
    public function google_searches_on_the_mount_root(): void
    {
        $connection = $this->google();
        Http::fake(['www.googleapis.com/drive/v3/files?*' => Http::response(['files' => [
            ['id' => 'file-1', 'name' => 'front.jpg', 'mimeType' => 'image/jpeg', 'parents' => ['root']],
        ]])]);

        $listing = app(Remote::class)->listing($connection, $connection->mountPath(), null, "Sunny's flat");
        $this->assertSame('file-1', $listing['remote'][0]['id']);
        Http::assertSent(fn ($request) => str_contains(urldecode($request->url()), "name contains 'Sunny\\'s flat' and trashed=false"));
    }

    #[Test]
    public function google_refuses_an_unknown_feed(): void
    {
        $connection = $this->google();
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('the google connector has no feed `unknown`');
        app(Remote::class)->listing($connection, $connection->mountPath()->child('@unknown'));
    }

    #[Test]
    public function google_signs_in_and_reads_a_thumbnail(): void
    {
        $connection = $this->google();
        Http::fake([
            'oauth2.googleapis.com/token' => Http::response(['access_token' => 'fresh', 'expires_in' => 3600]),
            'www.googleapis.com/drive/v3/files/file-1/thumbnail?*' => Http::response('thumb-bytes', 200, ['Content-Type' => 'image/webp']),
        ]);

        $connector = $connection->connector();
        $url = $connector->authorizeUrl('state-1', 'https://app.test/callback');
        parse_str((string) parse_url($url, PHP_URL_QUERY), $query);
        $this->assertSame('google-client', $query['client_id']);
        $this->assertSame('offline', $query['access_type']);
        $this->assertSame('consent', $query['prompt']);
        $this->assertSame('https://www.googleapis.com/auth/drive.readonly', $query['scope']);

        $credentials = $connector->exchange('code-1', 'https://app.test/callback');
        $this->assertSame('fresh', $credentials['access_token']);
        Http::assertSent(fn ($request) => $request->url() === 'https://oauth2.googleapis.com/token'
            && $request['client_id'] === 'google-client'
            && $request['client_secret'] === 'google-secret'
            && $request['code'] === 'code-1'
            && $request['scope'] === 'https://www.googleapis.com/auth/drive.readonly');

        // The size is clamped to the range the API accepts, and the MIME type defaults to JPEG.
        $thumbnail = app(Remote::class)->thumbnail($connection, 'file-1', 4);
        $this->assertSame('image/webp', $thumbnail->mime);
        $this->assertSame('thumb-bytes', $thumbnail->bytes);
        Http::assertSent(fn ($request) => str_contains($request->url(), '/thumbnail') && str_contains($request->url(), 'sz=w16'));

        Http::fake(['www.googleapis.com/drive/v3/files/other/thumbnail?*' => Http::response('bytes')]);
        $this->assertSame('image/jpeg', app(Remote::class)->thumbnail($connection, 'other', 9999)->mime);
        Http::assertSent(fn ($request) => str_contains($request->url(), 'sz=w2048'));
    }

    #[Test]
    public function google_reads_a_missing_file_as_null_and_another_error_as_a_failure(): void
    {
        $connection = $this->google();
        Http::fake(['www.googleapis.com/drive/v3/files/gone?*' => Http::response('', 404)]);
        $this->assertNull($connection->connector()->stat($connection, 'gone'));

        Http::fake(['www.googleapis.com/drive/v3/files/broken?*' => Http::response('', 500)]);
        $this->expectException(RemoteFailed::class);
        $connection->connector()->stat($connection, 'broken');
    }

    #[Test]
    public function google_reads_the_bytes_of_a_file_that_is_not_native(): void
    {
        $connection = $this->google();
        Http::fake(['www.googleapis.com/drive/v3/files/file-1?*' => Http::response(['mimeType' => 'application/pdf'])]);
        Http::fake(['www.googleapis.com/drive/v3/files/file-1?alt=media*' => Http::response(self::PDF, 200, ['Content-Type' => 'application/pdf'])]);
        // The stream is detached by the method: read it out.
        stream_get_contents($connection->connector()->read($connection, 'file-1'));
        Http::assertSent(fn ($request) => str_contains($request->url(), 'alt=media')
            && $request->hasHeader('Authorization', 'Bearer token'));
    }

    #[Test]
    public function google_needs_a_client_id_to_sign_in(): void
    {
        config(['cabinet.google.client_id' => null]);
        $this->expectException(Misconfigured::class);
        $this->expectExceptionMessage('CABINET_GOOGLE_CLIENT_ID is not set');
        $this->google()->connector()->authorizeUrl('state', 'https://app.test/callback');
    }

    #[Test]
    public function google_refuses_a_change_feed_without_a_start_token(): void
    {
        $connection = $this->google();
        Http::fake(['www.googleapis.com/drive/v3/changes/startPageToken' => Http::response(['noToken' => true])]);
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('Google Drive gave no start page token');
        $connection->connector()->changes($connection, null);
    }

    #[Test]
    public function google_follows_the_pages_of_the_change_feed(): void
    {
        $connection = $this->google();
        Http::fake([
            'www.googleapis.com/drive/v3/changes?*' => Http::sequence()
                ->push([
                    'changes' => [
                        ['fileId' => '', 'removed' => true],
                        'not an array',
                        ['fileId' => 'folder-1', 'file' => ['id' => 'folder-1', 'name' => 'Campaigns', 'mimeType' => 'application/vnd.google-apps.folder']],
                    ],
                    'nextPageToken' => 'page-2',
                ])
                ->push([
                    'changes' => [['fileId' => 'file-2', 'file' => ['id' => 'file-2', 'name' => 'brief.pdf', 'mimeType' => 'application/pdf', 'size' => '10']]],
                    'newStartPageToken' => 'start-3',
                ]),
        ]);

        $changes = $connection->connector()->changes($connection, 'start-2');
        $this->assertSame([], $changes->deleted);
        $this->assertSame('file-2', $changes->changed[0]->id);
        $this->assertSame('start-3', $changes->cursor);
    }

    #[Test]
    public function graph_follows_a_listing_page_cursor(): void
    {
        $connection = $this->graph();
        Http::fake(['graph.microsoft.com/v1.0/me/drives*' => Http::response(['value' => [], '@odata.nextLink' => 'https://graph.microsoft.com/v1.0/me/drives?page=2'])]);
        $listing = app(Remote::class)->listing($connection, $connection->mountPath());
        $this->assertSame('https://graph.microsoft.com/v1.0/me/drives?page=2', $listing['cursor']);

        // The cursor of the page is followed for the next page.
        app(Remote::class)->listing($connection, $connection->mountPath(), $listing['cursor']);
        Http::assertSent(fn ($request) => str_contains($request->url(), 'page=2'));
    }

    #[Test]
    public function graph_lists_the_children_of_a_drive_item(): void
    {
        $connection = $this->graph();
        Http::fake(['graph.microsoft.com/v1.0/drives/DRIVE/items/FOLDER/children' => Http::response(['value' => [
            ['id' => 'F2', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'size' => 12, 'parentReference' => ['driveId' => 'DRIVE', 'id' => 'FOLDER'], 'cTag' => 'c2'],
        ]])]);

        $page = $connection->connector()->list($connection, 'DRIVE:FOLDER', null);
        $this->assertSame('DRIVE:F2', $page->items[0]->id);
        $this->assertSame(Kind::Image, $page->items[0]->kind);
    }

    #[Test]
    public function graph_reads_the_children_of_a_drive_by_id(): void
    {
        $connection = $this->graph();
        Http::fake(['graph.microsoft.com/v1.0/drives/DRIVE/root/children' => Http::response(['value' => []])]);
        $this->assertSame([], $connection->connector()->list($connection, 'DRIVE', null)->items);
    }

    #[Test]
    public function graph_stats_a_drive_and_an_item(): void
    {
        $connection = $this->graph();
        Http::fake([
            'graph.microsoft.com/v1.0/drives/DRIVE' => Http::response(['id' => 'DRIVE', 'name' => 'OneDrive']),
            'graph.microsoft.com/v1.0/drives/DRIVE/items/F2' => Http::response(['id' => 'F2', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'parentReference' => ['driveId' => 'DRIVE']]),
        ]);

        $drive = $connection->connector()->stat($connection, 'DRIVE');
        $this->assertSame('DRIVE', $drive->id);
        $this->assertTrue($drive->folder);

        $file = $connection->connector()->stat($connection, 'DRIVE:F2');
        $this->assertSame('DRIVE:F2', $file->id);
        $this->assertSame(Kind::Image, $file->kind);
    }

    #[Test]
    public function graph_reads_a_missing_drive_and_missing_item_as_null(): void
    {
        $connection = $this->graph();
        Http::fake([
            'graph.microsoft.com/v1.0/drives/GONE' => Http::response('', 404),
            'graph.microsoft.com/v1.0/drives/DRIVE/items/GONE' => Http::response('', 404),
        ]);
        $this->assertNull($connection->connector()->stat($connection, 'GONE'));
        $this->assertNull($connection->connector()->stat($connection, 'DRIVE:GONE'));
    }

    #[Test]
    public function graph_refuses_to_read_a_drive_as_bytes(): void
    {
        $connection = $this->graph();
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('`DRIVE` is a drive, and a drive has no bytes');
        $connection->connector()->read($connection, 'DRIVE');
    }

    #[Test]
    public function graph_reads_a_thumbnail_in_the_three_sizes(): void
    {
        $connection = $this->graph();
        Http::fake([
            'graph.microsoft.com/v1.0/drives/DRIVE/items/F2/thumbnails/0/small' => Http::response(['url' => 'https://thumb.test/small']),
            'graph.microsoft.com/v1.0/drives/DRIVE/items/F2/thumbnails/0/medium' => Http::response(['url' => 'https://thumb.test/medium']),
            'graph.microsoft.com/v1.0/drives/DRIVE/items/F2/thumbnails/0/large' => Http::response(['url' => 'https://thumb.test/large']),
            'thumb.test/small' => Http::response('small-bytes', 200, ['Content-Type' => 'image/png']),
            'thumb.test/medium' => Http::response('medium-bytes', 200, ['Content-Type' => 'image/jpeg']),
            'thumb.test/large' => Http::response('large-bytes', 200, []),
        ]);

        $this->assertSame('small-bytes', app(Remote::class)->thumbnail($connection, 'DRIVE:F2', 64)->bytes);
        $this->assertSame('medium-bytes', app(Remote::class)->thumbnail($connection, 'DRIVE:F2', 100)->mime === 'image/jpeg' ? 'medium-bytes' : '');
        $this->assertSame('large-bytes', app(Remote::class)->thumbnail($connection, 'DRIVE:F2', 128)->bytes);
        // Without a content type the thumbnail is a JPEG.
        $this->assertSame('image/jpeg', app(Remote::class)->thumbnail($connection, 'DRIVE:F2', 128)->mime);
    }

    #[Test]
    public function graph_answers_no_thumbnail_for_an_item_without_a_link_or_a_failed_one(): void
    {
        $connection = $this->graph();
        Http::fake(['graph.microsoft.com/v1.0/drives/DRIVE/items/NO_LINK/thumbnails/0/*' => Http::response(['url' => null])]);
        $this->assertNull(app(Remote::class)->thumbnail($connection, 'DRIVE:NO_LINK', 32));

        Http::fake([
            'graph.microsoft.com/v1.0/drives/DRIVE/items/FAILED/thumbnails/0/*' => Http::response(['url' => 'https://thumb.test/failed']),
            'thumb.test/failed' => Http::response('', 500),
        ]);
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('Microsoft Graph answered 500 for a thumbnail');
        app(Remote::class)->thumbnail($connection, 'DRIVE:FAILED', 32);
    }

    #[Test]
    public function graph_answers_its_feeds_and_search(): void
    {
        $connection = $this->graph();
        Http::fake([
            'graph.microsoft.com/v1.0/me/drive/recent' => Http::response(['value' => [
                ['id' => 'F1', 'name' => 'front.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'parentReference' => ['driveId' => 'DRIVE'], 'cTag' => 'c1'],
            ]]),
            'graph.microsoft.com/v1.0/me/drive/sharedWithMe' => Http::response(['value' => []]),
            'graph.microsoft.com/v1.0/me/drive/root/search*' => Http::response(['value' => []]),
        ]);

        $this->assertSame('DRIVE:F1', app(Remote::class)->listing($connection, $connection->mountPath()->child('@recent'))['remote'][0]['id']);
        $this->assertSame('feed', app(Remote::class)->kind($connection, $connection->mountPath()->child('@recent')));
        app(Remote::class)->listing($connection, $connection->mountPath()->child('@shared'));
        Http::assertSent(fn ($request) => str_contains($request->url(), 'sharedWithMe'));
        app(Remote::class)->listing($connection, $connection->mountPath(), null, 'front');
        Http::assertSent(fn ($request) => str_contains($request->url(), '/root/search'));
    }

    #[Test]
    public function graph_refuses_an_unknown_feed(): void
    {
        $connection = $this->graph();
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('the graph connector has no feed `unknown`');
        app(Remote::class)->listing($connection, $connection->mountPath()->child('@unknown'));
    }

    #[Test]
    public function graph_needs_a_client_id_to_sign_in(): void
    {
        config(['cabinet.graph.client_id' => null]);
        $this->expectException(Misconfigured::class);
        $this->expectExceptionMessage('CABINET_GRAPH_CLIENT_ID is not set');
        $this->graph()->connector()->authorizeUrl('state', 'https://app.test/callback');
    }

    #[Test]
    public function graph_follows_the_pages_of_a_delta_and_gives_up_on_too_many(): void
    {
        $connection = $this->graph();
        Http::fake([
            'graph.microsoft.com/v1.0/me/drives' => Http::response(['value' => [['id' => 'DRIVE', 'name' => 'OneDrive']]]),
            'graph.microsoft.com/v1.0/drives/DRIVE/root/delta' => Http::response(['value' => [], '@odata.nextLink' => 'https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?page=2']),
            'graph.microsoft.com/v1.0/drives/DRIVE/root/delta?page=2' => Http::response(['value' => [], '@odata.deltaLink' => 'https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=final']),
        ]);
        $changes = $connection->connector()->changes($connection, null);
        $this->assertSame('[{"drive":"DRIVE","link":"https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=final"}]', $changes->cursor);

        // A delta that never ends is refused.
        Http::fake(['graph.microsoft.com/v1.0/drives/DRIVE/root/delta*' => Http::response(['value' => [], '@odata.nextLink' => 'https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?loop=1'])]);
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('the delta has too many pages');
        $connection->connector()->changes($connection, '[{"drive":"DRIVE","link":"https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?loop=1"}]');
    }

    #[Test]
    public function graph_reports_deleted_and_shared_items_of_a_delta(): void
    {
        $connection = $this->graph();
        Http::fake(['graph.microsoft.com/v1.0/drives/DRIVE/root/delta*' => Http::response(['value' => [
            'not an array',
            ['id' => null],
            ['id' => 'GONE', 'deleted' => ['state' => 'deleted'], 'parentReference' => ['driveId' => 'DRIVE']],
            ['id' => 'F2', 'name' => 'front.jpg', 'remoteItem' => ['id' => 'R2', 'name' => 'shared.jpg', 'file' => ['mimeType' => 'image/jpeg'], 'parentReference' => ['driveId' => 'OTHER', 'id' => 'R1']], 'file' => ['mimeType' => 'image/jpeg']],
        ]])]);
        $changes = $connection->connector()->changes($connection, '[{"drive":"DRIVE","link":"https://graph.microsoft.com/v1.0/drives/DRIVE/root/delta?token=one"}]');
        $this->assertSame(['DRIVE:GONE'], $changes->deleted);
        $this->assertSame('OTHER:R2', $changes->changed[0]->id);
        $this->assertSame('OTHER:R1', $changes->changed[0]->parent);
    }

    #[Test]
    public function dropbox_signs_in_with_basic_authentication(): void
    {
        $connection = $this->dropbox();
        Http::fake(['api.dropboxapi.com/oauth2/token' => Http::response(['access_token' => 'fresh', 'refresh_token' => 'new-refresh', 'expires_in' => 14400])]);

        $connector = $connection->connector();
        $url = $connector->authorizeUrl('state-1', 'https://app.test/callback');
        parse_str((string) parse_url($url, PHP_URL_QUERY), $query);
        $this->assertSame('dropbox-key', $query['client_id']);
        $this->assertSame('offline', $query['token_access_type']);

        $credentials = $connector->exchange('code-1', 'https://app.test/callback');
        $this->assertSame('fresh', $credentials['access_token']);
        $this->assertSame('new-refresh', $credentials['refresh_token']);
        Http::assertSent(fn ($request) => $request->url() === 'https://api.dropboxapi.com/oauth2/token'
            && $request->hasHeader('Authorization', 'Basic '.base64_encode('dropbox-key:dropbox-secret'))
            && $request['code'] === 'code-1');
    }

    #[Test]
    public function dropbox_lists_the_next_page_of_a_folder(): void
    {
        $connection = $this->dropbox();
        Http::fake([
            'api.dropboxapi.com/2/files/list_folder' => Http::response(['entries' => [], 'cursor' => 'cursor-a', 'has_more' => true]),
            'api.dropboxapi.com/2/files/list_folder/continue' => Http::response(['entries' => [
                ['.tag' => 'file', 'id' => 'id:abc', 'name' => 'front.jpg', 'size' => 123, 'rev' => 'r1', 'path_lower' => '/front.jpg'],
            ], 'cursor' => 'cursor-b', 'has_more' => false]),
        ]);

        $first = $connection->connector()->list($connection, null, null);
        $this->assertSame('cursor-a', $first->cursor);
        $second = $connection->connector()->list($connection, null, 'cursor-a');
        $this->assertSame('id:abc', $second->items[0]->id);
        $this->assertNull($second->cursor);
    }

    #[Test]
    public function dropbox_stats_a_missing_file_as_null(): void
    {
        $connection = $this->dropbox();
        Http::fake(['api.dropboxapi.com/2/files/get_metadata' => Http::response(['error_summary' => 'path/not_found/'], 409)]);
        $this->assertNull($connection->connector()->stat($connection, 'id:gone'));
    }

    #[Test]
    public function dropbox_reports_a_409_that_is_not_a_missing_path(): void
    {
        $connection = $this->dropbox();
        Http::fake(['api.dropboxapi.com/2/files/get_metadata' => Http::response(['error_summary' => 'too_many_write_operations'], 409)]);
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('too_many_write_operations');
        $connection->connector()->stat($connection, 'id:gone');
    }

    #[Test]
    public function dropbox_reads_a_thumbnail_in_the_sizes_the_api_takes(): void
    {
        $connection = $this->dropbox();
        Http::fake(['content.dropboxapi.com/2/files/get_thumbnail_v2' => Http::response('thumb', 200, ['Content-Type' => 'image/jpeg'])]);
        foreach ([16, 48, 100, 200, 400, 600, 900, 1200] as $size) {
            $this->assertSame('thumb', app(Remote::class)->thumbnail($connection, 'id:abc', $size)->bytes);
        }
        foreach (['w32h32', 'w64h64', 'w128h128', 'w256h256', 'w480h320', 'w640h480', 'w960h640', 'w1024h768'] as $expected) {
            Http::assertSent(fn ($request) => str_contains((string) $request->header('Dropbox-API-Arg')[0], '"'.$expected.'"'));
        }
    }

    #[Test]
    public function dropbox_reports_a_missing_path_and_a_failed_content_request(): void
    {
        $connection = $this->dropbox();
        Http::fake(['api.dropboxapi.com/2/files/get_metadata' => Http::response(['id' => 'id:abc'])]);
        $this->assertSame('id:abc', $connection->connector()->stat($connection, 'id:abc')->id);

        Http::fake(['content.dropboxapi.com/2/files/download' => Http::response('', 500, [])]);
        $this->expectException(RemoteFailed::class);
        $connection->connector()->read($connection, 'id:abc');
    }

    #[Test]
    public function dropbox_needs_its_key_to_sign_in(): void
    {
        config(['cabinet.dropbox.key' => null]);
        $this->expectException(Misconfigured::class);
        $this->expectExceptionMessage('CABINET_DROPBOX_KEY is not set');
        $this->dropbox()->connector()->authorizeUrl('state', 'https://app.test/callback');
    }

    #[Test]
    public function a_cloud_connector_reports_a_text_error(): void
    {
        $connection = $this->dropbox();
        Http::fake(['api.dropboxapi.com/2/files/get_metadata' => Http::response('plain failure text', 500)]);
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('plain failure text');
        $connection->connector()->stat($connection, 'id:abc');
    }

    #[Test]
    public function a_cloud_connector_reports_a_404_as_missing_and_a_401_as_authentication(): void
    {
        $connection = $this->dropbox();
        Http::fake(['api.dropboxapi.com/2/files/get_metadata' => Http::response(['error_summary' => 'path not found'], 404)]);
        try {
            $connection->connector()->stat($connection, 'id:abc');
            $this->fail('the connector should have failed');
        } catch (RemoteFailed $error) {
            $this->assertTrue($error->missing);
            $this->assertFalse($error->authentication);
            $this->assertSame('path not found', $error->getMessage());
        }

        Http::fake([
            'api.dropboxapi.com/oauth2/token' => Http::response(['access_token' => 'fresh', 'expires_in' => 3600]),
            'api.dropboxapi.com/2/files/list_folder/continue' => Http::response(['error_description' => 'token removed'], 401),
        ]);
        try {
            $connection->connector()->list($connection, null, 'cursor-a');
            $this->fail('the connector should have failed');
        } catch (RemoteFailed $error) {
            $this->assertTrue($error->authentication);
            $this->assertStringContainsString('is not allowed: token removed', $error->getMessage());
        }
    }

    #[Test]
    public function a_connection_without_a_token_is_refused(): void
    {
        $connection = $this->connection('connections/drive', 'google', [], [], null, null, 'Drive');
        $this->expectException(RemoteFailed::class);
        $this->expectExceptionMessage('the connection `Drive` is not signed in');
        $connection->connector()->stat($connection, 'file-1');
    }
}
