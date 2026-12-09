<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Folder;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Queue;
use PHPUnit\Framework\Attributes\Test;

final class MountsTest extends TestCase
{
    use HasConnections;

    /** A connection with a folder, a file at the root and a file inside the folder. */
    private function marketing(): array
    {
        Queue::fake();
        $fake = $this->fakeConnector();
        $fake->addFolder('campaigns', 'Campaigns');
        $fake->addFile('f1', 'front.png', self::png(4, 4), null, 'v1');
        $fake->addFile('f2', 'brief.pdf', self::PDF, 'campaigns', 'v2');
        $fake->feedItems['recent'] = ['f2'];
        $connection = $this->connection('connections/marketing', 'fake', ['site' => 'acme'], ['token' => 't'], ['accepts' => ['image', 'pdf']]);
        $entry = Folder::at('connections/marketing')->useRemote($connection, 'f2');

        return [$connection, $fake, $entry];
    }

    #[Test]
    public function it_lists_a_mount_with_remote_folders_files_feeds_and_entries(): void
    {
        [$connection, $fake, $entry] = $this->marketing();

        $listing = $this->getJson('/cabinet/folders?path=connections/marketing')->assertOk();
        $listing->assertJsonPath('folder', [
            'path' => 'connections/marketing',
            'name' => 'marketing',
            'label' => 'Marketing',
            'kind' => 'mount',
            'editable' => false,
        ]);
        $listing->assertJsonPath('breadcrumbs', [
            ['path' => '', 'label' => 'Files'],
            ['path' => 'connections', 'label' => 'connections'],
            ['path' => 'connections/marketing', 'label' => 'Marketing'],
        ]);
        $listing->assertJsonPath('folders', [
            ['path' => 'connections/marketing/@recent', 'name' => '@recent', 'label' => 'Recent', 'kind' => 'feed', 'editable' => false],
            ['path' => 'connections/marketing/@shared', 'name' => '@shared', 'label' => 'Shared', 'kind' => 'feed', 'editable' => false],
            ['path' => 'connections/marketing/Campaigns', 'name' => 'Campaigns', 'label' => 'Campaigns', 'kind' => 'mount', 'editable' => false],
        ]);
        $listing->assertJsonPath('rules', ['accepts' => ['image', 'pdf'], 'sources' => [], 'max_bytes' => null, 'single' => false, 'variants' => []]);
        $listing->assertJsonPath('cursor', null);
        $listing->assertJsonPath('entries.0.id', $entry->id);

        // The remote file has exactly the fields that react/src/types.ts reads.
        $remote = $listing->json('remote.0');
        $this->assertSame([
            'id', 'parent', 'name', 'folder', 'kind', 'mime', 'size', 'version', 'modified', 'web_url',
            'connection', 'thumbnail_url', 'entry_id',
        ], array_keys($remote));
        $this->assertSame('f1', $remote['id']);
        $this->assertSame('front.png', $remote['name']);
        $this->assertSame('image', $remote['kind']);
        $this->assertSame('image/png', $remote['mime']);
        $this->assertSame(strlen(self::png(4, 4)), $remote['size']);
        $this->assertSame('v1', $remote['version']);
        $this->assertSame('2026-12-10T09:00:00Z', $remote['modified']);
        $this->assertSame($connection->id, $remote['connection']);
        $this->assertSame("/cabinet/connections/{$connection->id}/thumbnails/f1", $remote['thumbnail_url']);
        $this->assertNull($remote['entry_id']);

        // Inside the folder: the file, and the entry that lives elsewhere stays in `remote`.
        $this->getJson('/cabinet/folders?path=connections/marketing/Campaigns')->assertOk()
            ->assertJsonPath('folder.kind', 'mount')
            ->assertJsonPath('folders', [])
            ->assertJsonPath('remote.0.name', 'brief.pdf')
            ->assertJsonPath('remote.0.entry_id', $entry->id)
            ->assertJsonPath('entries', []);

        // The feeds.
        $this->getJson('/cabinet/folders?path=connections/marketing/@recent')->assertOk()
            ->assertJsonPath('folder.kind', 'feed')
            ->assertJsonPath('remote.0.name', 'brief.pdf');
        $this->getJson('/cabinet/folders?path=connections/marketing/@shared')->assertOk()
            ->assertJsonPath('folder.kind', 'feed')
            ->assertJsonPath('remote', []);

        // Search and a folder that does not exist.
        $this->getJson('/cabinet/folders?path=connections/marketing&search=front')->assertOk()
            ->assertJsonCount(1, 'remote')->assertJsonPath('remote.0.name', 'front.png');
        $this->getJson('/cabinet/folders?path=connections/marketing/Nope')->assertNotFound()->assertExactJson(['message' => 'no folder `connections/marketing/Nope`']);
        $this->getJson('/cabinet/folders?path=connections/marketing/@recent/deeper')->assertNotFound();
    }

    #[Test]
    public function a_listing_page_and_a_folder_id_are_cached_for_sixty_seconds(): void
    {
        [, $fake] = $this->marketing();

        $this->getJson('/cabinet/folders?path=connections/marketing')->assertOk();
        $calls = count($fake->calls);
        $this->assertGreaterThan(0, $calls);
        $this->getJson('/cabinet/folders?path=connections/marketing')->assertOk();
        $this->assertSame($calls, count($fake->calls), 'the second page comes from the cache');

        // The folder ID of Campaigns is found by walking from the root once.
        $this->getJson('/cabinet/folders?path=connections/marketing/Campaigns')->assertOk();
        $calls = count($fake->calls);
        $this->assertContains('list:campaigns', $fake->calls);
        $this->getJson('/cabinet/folders?path=connections/marketing/Campaigns')->assertOk();
        $this->assertSame($calls, count($fake->calls), 'the second folder page comes from the cache');
    }

    #[Test]
    public function a_mount_is_read_only(): void
    {
        [$connection] = $this->marketing();

        $this->postJson('/cabinet/folders', ['parent' => 'connections/marketing', 'name' => 'New'])->assertStatus(422)
            ->assertExactJson(['message' => 'mounts are read-only']);
        $this->post('/cabinet/entries', ['folder' => 'connections/marketing', 'file' => UploadedFile::fake()->createWithContent('photo.png', self::png(4, 4))], ['Accept' => 'application/json'])
            ->assertStatus(422)->assertExactJson(['message' => 'mounts are read-only']);
        $this->deleteJson('/cabinet/folders', ['path' => 'connections/marketing'])->assertStatus(422)
            ->assertExactJson(['message' => 'mounts are read-only']);
        $this->assertDatabaseHas('cabinet_connections', ['id' => $connection->id]);
    }

    #[Test]
    public function a_thumbnail_is_cached_for_one_day(): void
    {
        [$connection, $fake] = $this->marketing();

        $this->get("/cabinet/connections/{$connection->id}/thumbnails/f1?size=64")->assertOk()
            ->assertHeader('Content-Type', 'image/png')
            ->assertSee("\x89PNG", false);
        $this->assertSame(1, $fake->thumbnails);
        $this->get("/cabinet/connections/{$connection->id}/thumbnails/f1?size=64")->assertOk();
        $this->assertSame(1, $fake->thumbnails, 'the second thumbnail comes from the cache');
        $this->get("/cabinet/connections/{$connection->id}/thumbnails/f1?size=128")->assertOk();
        $this->assertSame(2, $fake->thumbnails, 'another size is another thumbnail');
    }

    #[Test]
    public function a_connection_appears_as_a_mount_folder_in_its_parent(): void
    {
        [$connection] = $this->marketing();

        $this->getJson('/cabinet/folders?path=connections')->assertOk()
            ->assertJsonPath('folders', [[
                'path' => 'connections/marketing',
                'name' => 'marketing',
                'label' => 'Marketing',
                'kind' => 'mount',
                'editable' => false,
            ]]);
        $this->assertSame('connections/marketing', $connection->mount);
    }

    #[Test]
    public function a_failed_connection_stays_in_the_listing(): void
    {
        [$connection] = $this->marketing();
        $connection->forceFill(['state' => 'failed', 'error' => 'the sign-in failed'])->save();

        // The mount stays in the listing: the entries keep their copies.
        $this->getJson('/cabinet/folders?path=connections/marketing')->assertOk();
        $this->getJson('/cabinet/connections')->assertOk()
            ->assertJsonPath('0.state', 'failed')
            ->assertJsonPath('0.error', 'the sign-in failed');
    }
}
