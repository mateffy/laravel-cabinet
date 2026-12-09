<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Cabinet;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\ConnectorField;
use Cabinet\Connectors\Files\Sftp;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Connectors\SyncPolicy;
use Cabinet\Kind;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use League\Flysystem\Filesystem as Flysystem;
use League\Flysystem\InMemory\InMemoryFilesystemAdapter;
use PHPUnit\Framework\Attributes\Test;

final class ConnectorsTest extends TestCase
{
    use HasConnections;

    #[Test]
    public function a_remote_item_has_the_fields_of_section_9_2(): void
    {
        $item = new RemoteItem(
            id: '01ABC',
            parent: '01PQR',
            name: 'front.jpg',
            kind: Kind::Image,
            mime: 'image/jpeg',
            size: 2516582,
            version: '"c:{…},2"',
            modified: '2026-12-10T09:00:00Z',
            webUrl: 'https://acme.sharepoint.com/front.jpg',
        );

        $this->assertSame([
            'id' => '01ABC',
            'parent' => '01PQR',
            'name' => 'front.jpg',
            'folder' => false,
            'kind' => 'image',
            'mime' => 'image/jpeg',
            'size' => 2516582,
            'version' => '"c:{…},2"',
            'modified' => '2026-12-10T09:00:00Z',
            'web_url' => 'https://acme.sharepoint.com/front.jpg',
        ], $item->toArray());
    }

    #[Test]
    public function capabilities_and_fields_have_the_names_of_the_specification(): void
    {
        $this->assertSame(['thumbnails', 'changes', 'feeds', 'search', 'oauth'], array_map(fn (Capability $capability) => $capability->value, Capability::cases()));
        $this->assertSame(['name' => 'host', 'label' => 'Host', 'type' => 'text', 'required' => true], ConnectorField::text('host', 'Host', true)->toArray());
    }

    #[Test]
    public function the_sync_policy_keeps_the_defaults_for_unknown_values(): void
    {
        $this->assertSame(['on_change' => 'update', 'on_delete' => 'keep'], SyncPolicy::fromArray(null)->toArray());
        $this->assertSame(['on_change' => 'keep', 'on_delete' => 'delete'], SyncPolicy::fromArray(['on_change' => 'keep', 'on_delete' => 'delete'])->toArray());
        $this->assertSame(['on_change' => 'update', 'on_delete' => 'keep'], SyncPolicy::fromArray(['on_change' => 'nonsense', 'on_delete' => 'nonsense'])->toArray());
    }

    #[Test]
    public function a_file_system_connector_lists_reads_and_stats_through_flysystem(): void
    {
        $filesystem = new Flysystem(new InMemoryFilesystemAdapter);
        $png = self::png(4, 4);
        $filesystem->write('Campaigns/front.png', $png);
        $filesystem->write('notes.txt', 'notes');
        $filesystem->createDirectory('Campaigns/old');

        $connector = app(Cabinet::class)->connectorNamed('sftp');
        $this->assertInstanceOf(Sftp::class, $connector);
        $connector->using($filesystem);
        $connection = $this->connection('connections/files', 'sftp', ['host' => 'files.example', 'username' => 'me'], ['password' => 'secret']);

        $page = $connector->list($connection, '', null);
        $this->assertSame(['Campaigns', 'notes.txt'], array_map(fn (RemoteItem $item) => $item->name, $page->items));
        $this->assertTrue($page->items[0]->folder);
        $this->assertNull($page->items[0]->version);

        $page = $connector->list($connection, 'Campaigns', null);
        $this->assertSame(['old', 'front.png'], array_map(fn (RemoteItem $item) => $item->name, $page->items));

        $file = $connector->stat($connection, 'Campaigns/front.png');
        $this->assertNotNull($file);
        $this->assertSame(Kind::Image, $file->kind);
        $this->assertSame(strlen($png), $file->size);
        $this->assertSame($png, stream_get_contents($connector->read($connection, 'Campaigns/front.png')));
        $this->assertNotNull($file->modified);
        $this->assertStringContainsString(':', (string) $file->version);
        $this->assertNull($connector->stat($connection, 'nope.txt'));
    }
}
