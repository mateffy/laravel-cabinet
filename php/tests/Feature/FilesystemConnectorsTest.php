<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Connectors\Files\Ftp;
use Cabinet\Connectors\Files\Filesystem;
use Cabinet\Connectors\Files\S3;
use Cabinet\Connectors\Files\Sftp;
use Cabinet\Connectors\Files\Webdav;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Tests\Fixtures\HasConnections;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Storage;
use League\Flysystem\Filesystem as Flysystem;
use League\Flysystem\FilesystemOperator;
use League\Flysystem\InMemory\InMemoryFilesystemAdapter;
use PHPUnit\Framework\Attributes\Test;
use ReflectionMethod;

/** The file-system connectors: the four Flysystem builds and the failure paths around them. */
final class FilesystemConnectorsTest extends TestCase
{
    use HasConnections;

    private function connector(string $name): Filesystem
    {
        $connector = match ($name) {
            's3' => new S3,
            'ftp' => new Ftp,
            'sftp' => new Sftp,
            default => new Webdav,
        };

        return $connector;
    }

    /** A protected method of a connector, for the helpers that only its own `build()` calls. */
    private function invoke(Filesystem $connector, string $method, mixed ...$arguments): mixed
    {
        $reflection = new ReflectionMethod($connector, $method);
        $reflection->setAccessible(true);

        return $reflection->invoke($connector, ...$arguments);
    }

    #[Test]
    public function each_file_system_connector_builds_its_disk_from_the_config_and_credentials(): void
    {
        // Each adapter package is a dev dependency, so every build runs end to end.
        $cases = [
            'sftp' => [['host' => 'files.example', 'username' => 'me', 'root' => '/home/me'], ['password' => 'secret', 'private_key' => 'KEY']],
            'ftp' => [['host' => 'ftp.example', 'port' => '2121'], ['password' => 'secret']],
            's3' => [['bucket' => 'files', 'region' => 'eu-west-1', 'endpoint' => 'https://minio.test'], ['key' => 'AKIA', 'secret' => 'shh']],
            'webdav' => [['url' => 'https://dav.example/remote.php', 'username' => 'me'], ['password' => '  secret  ']],
        ];

        foreach ($cases as $name => [$config, $credentials]) {
            $filesystem = $this->invoke($this->connector($name), 'build', $this->connection("connections/{$name}", $name, $config, $credentials));
            $this->assertInstanceOf(FilesystemOperator::class, $filesystem, $name);
            $this->assertTrue(method_exists($filesystem, 'listContents'), $name);
        }
    }

    #[Test]
    public function the_config_and_credential_helpers_keep_their_defaults(): void
    {
        $connector = $this->connector('sftp');
        $connection = $this->connection('connections/files', 'sftp', ['host' => '  files.example  ', 'port' => 'nonsense', 'root' => ['not' => 'scalar']], ['password' => 42.0]);

        $this->assertSame('files.example', $this->invoke($connector, 'configText', $connection, 'host'));
        $this->assertSame('fallback', $this->invoke($connector, 'configText', $connection, 'missing', 'fallback'));
        // A config value that is not a scalar keeps the default, as does a missing one.
        $this->assertSame('fallback', $this->invoke($connector, 'configText', $connection, 'root', 'fallback'));
        $this->assertSame(22, $this->invoke($connector, 'configNumber', $connection, 'port', 22));
        $this->assertSame(21, $this->invoke($connector, 'configNumber', $connection, 'missing', 21));

        // A credential that is a number becomes text; one that is missing, empty or not scalar is null.
        $this->assertSame('42', $this->invoke($connector, 'credentialText', ['password' => 42.0], 'password'));
        $this->assertNull($this->invoke($connector, 'credentialText', ['password' => ''], 'password'));
        $this->assertNull($this->invoke($connector, 'credentialText', ['password' => null], 'password'));
        $this->assertNull($this->invoke($connector, 'credentialText', ['password' => ['no']], 'password'));
        $this->assertNull($this->invoke($connector, 'credentialText', [], 'password'));
    }

    #[Test]
    public function a_missing_adapter_package_is_a_configuration_error(): void
    {
        $connector = $this->connector('s3');
        $this->expectException(Misconfigured::class);
        $this->expectExceptionMessage('the `s3` connector needs `league/flysystem-nope`; run `composer require league/flysystem-nope`');
        $this->invoke($connector, 'needs', 'League\Flysystem\Nope\NopeAdapter', 'league/flysystem-nope');
    }

    #[Test]
    public function the_connectors_use_the_flysystem_they_are_given(): void
    {
        $filesystem = new Flysystem(new InMemoryFilesystemAdapter);
        $filesystem->write('Campaigns/front.png', self::png(4, 4));
        $connector = $this->connector('sftp')->using($filesystem);
        $connection = $this->connection('connections/files', 'sftp');

        $this->assertSame($filesystem, $connector->filesystem($connection));
        $this->assertSame('Campaigns/front.png', $connector->list($connection, 'Campaigns', null)->items[0]->id);
    }

    #[Test]
    public function a_file_that_is_gone_is_a_missing_remote_failure(): void
    {
        $filesystem = new Flysystem(new InMemoryFilesystemAdapter);
        $connector = $this->connector('sftp')->using($filesystem);
        $connection = $this->connection('connections/files', 'sftp');

        try {
            $connector->read($connection, 'gone.txt');
            $this->fail('the read should have failed');
        } catch (RemoteFailed $error) {
            $this->assertTrue($error->missing);
        }

        $this->assertNull($connector->stat($connection, ''));
        $this->assertNull($connector->stat($connection, 'gone.txt'));
    }

    #[Test]
    public function a_disk_that_is_not_a_file_system_adapter_is_a_configuration_error(): void
    {
        // `Storage::build()` returns a `FilesystemAdapter` for the built-in drivers; a custom driver
        // that returns something else is refused.
        Storage::extend('not-an-adapter', fn () => new class
        {
            public function driver(): string
            {
                return 'nope';
            }
        });

        $connector = $this->connector('sftp');
        $this->expectException(Misconfigured::class);
        $this->expectExceptionMessage('cabinet could not build the file system of the connection');
        $this->invoke($connector, 'disk', ['driver' => 'not-an-adapter']);
    }

    #[Test]
    public function a_file_system_connector_has_no_thumbnail_and_no_change_feed(): void
    {
        $connector = $this->connector('ftp');
        $this->assertNotInstanceOf(\Cabinet\Connectors\SupportsThumbnails::class, $connector);
        $this->assertNotInstanceOf(\Cabinet\Connectors\SupportsChanges::class, $connector);
        $this->assertSame([], $connector->capabilities());
        $this->assertSame('FTP', $connector->label());
        $this->assertSame('WebDAV', $this->connector('webdav')->label());
        $this->assertSame('Amazon S3', $this->connector('s3')->label());
    }
}
