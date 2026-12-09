<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Remote;
use Cabinet\Connectors\SyncPolicy;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Models\Folder as FolderRow;
use Cabinet\Models\Reference;
use Cabinet\Tests\Conformance\Contact;
use Cabinet\Tests\Conformance\TestConnector;
use Cabinet\Tests\ConformanceApp;
use Illuminate\Support\Facades\Queue;
use Orchestra\Testbench\TestCase;
use PHPUnit\Framework\Attributes\Test;

/**
 * One SQLite database, written by one package and read by the other
 * (`spec/conformance/cross-db.sh`).
 *
 * The protocol, the same in both directions:
 * - `fill`: migrate, then a user folder `exchange` with `a.txt`, `b.txt`, `photo.png` and a link,
 *   a `test` connection at `connections/exchange` with the remote file `f1`, and `photo.png` in
 *   the `gallery` of contact 1.
 * - `change`: read what the other package wrote, then rename `b.txt` to `c.txt`, move `a.txt` to
 *   `contacts/1/documents`, rename the connection, set its policy to `keep`, detach the remote
 *   file, add the folder `extra` with `from-second.txt`, and attach `photo.png` to `cover`.
 * - `verify`: the whole result of `change`.
 *
 * The disk is a directory next to the database, shared by both packages, so each one reads the
 * bytes that the other wrote. The app key is the one of the API fixtures.
 */
final class CrossDbTest extends TestCase
{
    use ConformanceApp;

    private const ALPHA = 'alpha';

    private const BETA = 'beta';

    private const GAMMA = 'gamma';

    protected function defineEnvironment($app): void
    {
        $database = self::database();
        $app['config']->set('database.default', 'cross');
        $app['config']->set('database.connections.cross', [
            'driver' => 'sqlite',
            'database' => $database,
            'prefix' => '',
            'foreign_key_constraints' => true,
        ]);
        $root = dirname($database).'/files';
        if (! is_dir($root)) {
            mkdir($root, 0777, true);
        }
        $app['config']->set('filesystems.disks.local', ['driver' => 'local', 'root' => $root]);
        $this->defineConformance($app);
    }

    protected function setUp(): void
    {
        if (getenv('CABINET_TEST_DATABASE') === false) {
            $this->markTestSkipped('CABINET_TEST_DATABASE is not set: run spec/conformance/cross-db.sh');
        }
        parent::setUp();
        Queue::fake();
    }

    #[Test]
    public function fill(): void
    {
        $this->artisan('migrate:fresh', ['--force' => true])->assertSuccessful();

        Folder::at(FolderPath::root())->create('exchange');
        Folder::at('exchange')->addBytes('a.txt', self::ALPHA);
        Folder::at('exchange')->addBytes('b.txt', self::BETA);
        $photo = Folder::at('exchange')->addBytes('photo.png', self::pixel());
        Folder::at('exchange')->addUrl('https://example.com/report');
        $connection = self::connection();
        Folder::at('connections/exchange')->useRemote($connection, 'f1');
        $this->contact()->references('gallery')->attach($photo);

        $this->saw('php', 'the fill');
    }

    #[Test]
    public function change(): void
    {
        $this->verifyFill();

        $this->entry('exchange', 'b.txt')->rename('c.txt');
        $this->entry('exchange', 'a.txt')->moveTo('contacts/1/documents');
        $connection = Connection::query()->where('mount', 'connections/exchange')->firstOrFail();
        $connection->name = 'Exchange 2';
        $connection->policy = SyncPolicy::fromArray(['on_change' => 'keep', 'on_delete' => 'keep'])->toArray();
        $connection->save();
        app(Remote::class)->copy($this->entry('connections/exchange', 'front.png'));
        Folder::at(FolderPath::root())->create('extra');
        Folder::at('extra')->addBytes('from-second.txt', self::GAMMA);
        $this->contact()->references('cover')->attach($this->entry('exchange', 'photo.png'));

        $this->saw('php', 'the change');
    }

    #[Test]
    public function verify(): void
    {
        $this->verifyChange();

        $this->saw('php', 'the result');
    }

    /** Reads what the other package wrote. */
    private function verifyFill(): void
    {
        $this->assertEntry('exchange', 'a.txt', ['source' => 'disk', 'kind' => 'text', 'mime' => 'text/plain'], self::ALPHA);
        $this->assertEntry('exchange', 'b.txt', ['source' => 'disk', 'kind' => 'text', 'mime' => 'text/plain'], self::BETA);
        $this->assertEntry('exchange', 'photo.png', ['source' => 'disk', 'kind' => 'image', 'mime' => 'image/png'], self::pixel());
        $link = $this->assertEntry('exchange', 'example.com∕report', ['source' => 'link', 'kind' => 'link']);
        $this->assertSame('https://example.com/report', $link->originalUrl());

        $connection = $this->connectionRow();
        $this->assertSame('test', $connection->connector);
        $this->assertSame('Exchange', $connection->name);
        $this->assertSame('active', $connection->state);

        $remote = $this->entry('connections/exchange', 'front.png');
        $this->assertSame('test', $remote->source);
        $this->assertSame('f1', $remote->external_id);
        $this->assertSame('pending', $remote->sync_state);
        $this->assertSame($connection->id, $remote->connection_id);

        $this->assertSame([$this->entry('exchange', 'photo.png')->id], $this->referenceIds('gallery'));
        $this->assertSame(5, Entry::query()->count());
    }

    /** The whole result of `change`. */
    private function verifyChange(): void
    {
        $photo = $this->entry('exchange', 'photo.png');

        $this->assertEntry('exchange', 'c.txt', ['source' => 'disk', 'kind' => 'text', 'mime' => 'text/plain'], self::BETA);
        $this->assertEntry('exchange', 'photo.png', ['source' => 'disk', 'kind' => 'image', 'mime' => 'image/png'], self::pixel());
        $link = $this->assertEntry('exchange', 'example.com∕report', ['source' => 'link', 'kind' => 'link']);
        $this->assertSame('https://example.com/report', $link->originalUrl());
        $this->assertEntry('contacts/1/documents', 'a.txt', ['source' => 'disk', 'kind' => 'text'], self::ALPHA);
        $this->assertEntry('extra', 'from-second.txt', ['source' => 'disk', 'kind' => 'text'], self::GAMMA);

        $remote = $this->entry('connections/exchange', 'front.png');
        $this->assertSame('test', $remote->source);
        $this->assertSame('f1', $remote->external_id);
        $this->assertSame('ready', $remote->sync_state);
        $this->assertSame('v1', $remote->version);
        $this->assertSame(self::pixel(), $remote->bytes());

        $folders = FolderRow::query()->pluck('path')->sort()->values()->all();
        $this->assertSame(['connections', 'connections/exchange', 'exchange', 'extra'], $folders);

        $connection = $this->connectionRow();
        $this->assertSame('Exchange 2', $connection->name);
        $this->assertSame(['on_change' => 'keep', 'on_delete' => 'keep'], $connection->policy);
        $this->assertSame(1, Connection::query()->count());

        $cover = $this->contact()->references('cover')->ids();
        $this->assertSame([$photo->id], $cover);
        $this->assertSame(['cover', 'gallery'], Reference::query()->orderBy('role')->pluck('role')->all());
        $this->assertSame(2, Reference::query()->count());
        $this->assertSame(6, Entry::query()->count());
    }

    /** @param  array<string, mixed>  $expected */
    private function assertEntry(string $folder, string $name, array $expected, ?string $bytes = null): Entry
    {
        $entry = $this->entry($folder, $name);
        foreach ($expected as $key => $value) {
            $actual = $entry->getAttribute($key);
            $this->assertSame($value, $actual instanceof \BackedEnum ? $actual->value : $actual, "{$folder}/{$name}: {$key}");
        }
        if ($bytes !== null) {
            $this->assertSame($bytes, $entry->bytes(), "{$folder}/{$name}: bytes");
        }

        return $entry;
    }

    private function entry(string $folder, string $name): Entry
    {
        return Entry::query()->where('folder', $folder)->where('name', $name)->firstOrFail();
    }

    private function connectionRow(): Connection
    {
        return Connection::query()->where('mount', 'connections/exchange')->firstOrFail();
    }

    /** @return list<string> */
    private function referenceIds(string $role): array
    {
        return $this->contact()->references($role)->ids();
    }

    private function contact(): Contact
    {
        return new Contact(['id' => 1, 'name' => 'Acme Corp']);
    }

    private static function connection(): Connection
    {
        return Connection::query()->create([
            'connector' => 'test',
            'name' => 'Exchange',
            'mount' => 'connections/exchange',
            'config' => [],
            'credentials' => null,
            'rules' => null,
            'policy' => SyncPolicy::default()->toArray(),
            'state' => 'active',
        ]);
    }

    private static function pixel(): string
    {
        return (string) hex2bin(TestConnector::PIXEL_HEX);
    }

    private static function database(): string
    {
        return (string) getenv('CABINET_TEST_DATABASE');
    }

    private function saw(string $side, string $what): void
    {
        fwrite(STDERR, sprintf(
            "%s saw %s: %d entries, %d folders, %d connections, %d references\n",
            $side,
            $what,
            Entry::query()->count(),
            FolderRow::query()->count(),
            Connection::query()->count(),
            Reference::query()->count(),
        ));
    }
}
