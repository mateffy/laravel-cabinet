<?php

namespace Cabinet\Tests\Conformance;

use Cabinet\Connectors\BaseConnector;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Connectors\RemotePage;
use Cabinet\Connectors\RemoteThumbnail;
use Cabinet\Connectors\SupportsThumbnails;
use Cabinet\Connectors\UsesFolderIds;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;

/**
 * The `test` connector of the conformance fixture app: a fixed remote tree, in memory. The same
 * tree as the Rust fixture (`rust/tests/fixture/mod.rs`).
 */
final class TestConnector extends BaseConnector implements SupportsThumbnails, UsesFolderIds
{
    /** The bytes of `front.png` and `logo.png`: a 1 × 1 PNG, the same in both packages. */
    public const PIXEL_HEX = '89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c49444154789c63f8cfc0000003010100c9fe92ef0000000049454e44ae426082';

    public function name(): string
    {
        return 'test';
    }

    public function label(): string
    {
        return 'Test files';
    }

    public function capabilities(): array
    {
        return [Capability::Thumbnails];
    }

    /** The fixed tree: a folder and two files at the root, one file inside the folder. */
    public static function items(): array
    {
        $png = (string) hex2bin(self::PIXEL_HEX);
        $pdf = "%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";

        return [
            new RemoteItem(id: 'd1', name: 'Campaigns', folder: true, version: 'v1'),
            new RemoteItem(id: 'f1', name: 'front.png', kind: Kind::Image, mime: 'image/png', size: strlen($png), version: 'v1', modified: '2026-12-10T09:00:00Z', webUrl: 'https://test.example/f1'),
            new RemoteItem(id: 'f2', name: 'brief.pdf', kind: Kind::Pdf, mime: 'application/pdf', size: strlen($pdf), version: 'v1', modified: '2026-12-10T09:00:00Z', webUrl: 'https://test.example/f2'),
            new RemoteItem(id: 'f3', parent: 'd1', name: 'logo.png', kind: Kind::Image, mime: 'image/png', size: strlen($png), version: 'v1', modified: '2026-12-10T09:00:00Z', webUrl: 'https://test.example/f3'),
        ];
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        $items = array_values(array_filter(self::items(), fn (RemoteItem $item) => $item->parent === $folder));

        return new RemotePage($items);
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        foreach (self::items() as $item) {
            if ($item->id === $id) {
                return $item;
            }
        }

        return null;
    }

    public function read(Connection $connection, string $id)
    {
        $bytes = match ($id) {
            'f1', 'f3' => (string) hex2bin(self::PIXEL_HEX),
            'f2' => "%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n",
            default => null,
        };
        if ($bytes === null) {
            throw new RemoteFailed("the test connector has nothing at `{$id}`", missing: true);
        }
        $stream = fopen('php://temp', 'w+b');
        fwrite($stream, $bytes);
        rewind($stream);

        return $stream;
    }

    public function thumbnail(Connection $connection, string $id, int $size): ?RemoteThumbnail
    {
        return $id === 'f1' ? new RemoteThumbnail('thumbnail of front.png', 'image/png') : null;
    }
}
