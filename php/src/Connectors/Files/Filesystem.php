<?php

namespace Cabinet\Connectors\Files;

use Cabinet\Connectors\BaseConnector;
use Cabinet\Connectors\RemoteItem;
use Cabinet\Connectors\RemotePage;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Support\Files as Names;
use Illuminate\Filesystem\FilesystemAdapter;
use Illuminate\Support\Facades\Storage;
use League\Flysystem\FileAttributes;
use League\Flysystem\FilesystemException;
use League\Flysystem\FilesystemOperator;
use League\Flysystem\StorageAttributes;

/**
 * A file system of a connection, through Flysystem: SFTP, FTP, WebDAV or S3. The path is the
 * identity and the version is the modified time and the size, as specification section 9.1.
 */
abstract class Filesystem extends BaseConnector
{
    private ?FilesystemOperator $filesystem = null;

    /** Builds the Flysystem file system of a connection from its `config` and `credentials`. */
    abstract protected function build(Connection $connection): FilesystemOperator;

    /** Uses `$filesystem` for every connection. A test gives an in-memory adapter. */
    public function using(FilesystemOperator $filesystem): static
    {
        $this->filesystem = $filesystem;

        return $this;
    }

    public function filesystem(Connection $connection): FilesystemOperator
    {
        return $this->filesystem ??= $this->build($connection);
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage
    {
        try {
            $listing = $this->filesystem($connection)->listContents($folder ?? '', false);
        } catch (FilesystemException $error) {
            throw new RemoteFailed($error->getMessage(), missing: true);
        }
        $items = [];
        foreach ($listing as $attributes) {
            $items[] = $this->item($attributes);
        }
        usort($items, fn (RemoteItem $a, RemoteItem $b) => ($b->folder <=> $a->folder) ?: strcasecmp($a->name, $b->name) ?: strcmp($a->name, $b->name));

        return new RemotePage($items);
    }

    public function stat(Connection $connection, string $id): ?RemoteItem
    {
        if ($id === '') {
            return null;
        }
        try {
            foreach ($this->filesystem($connection)->listContents(self::parentOf($id) ?? '', false) as $attributes) {
                if ($attributes->path() === $id) {
                    return $this->item($attributes);
                }
            }
        } catch (FilesystemException) {
            return null;
        }

        return null;
    }

    public function read(Connection $connection, string $id)
    {
        try {
            return $this->filesystem($connection)->readStream($id);
        } catch (FilesystemException $error) {
            throw new RemoteFailed($error->getMessage(), missing: true);
        }
    }

    /** One item of a listing, with the path as the identity. */
    private function item(StorageAttributes $attributes): RemoteItem
    {
        $path = $attributes->path();
        $name = basename($path);
        $folder = $attributes->isDir();
        $etag = $attributes->extraMetadata()['etag'] ?? null;
        $size = $attributes instanceof FileAttributes ? $attributes->fileSize() : null;
        $mime = $attributes instanceof FileAttributes ? $attributes->mimeType() : null;
        $modified = $attributes->lastModified();

        return new RemoteItem(
            id: $path,
            parent: self::parentOf($path),
            name: $name,
            folder: $folder,
            kind: $folder ? Kind::Other : Kind::ofFile($mime ?? '', $name),
            mime: $mime,
            size: $size,
            version: $folder ? null : (is_string($etag) && $etag !== '' ? $etag : ($modified === null ? null : "{$modified}:".($size ?? 0))),
            modified: $modified === null ? null : gmdate('Y-m-d\TH:i:s\Z', $modified),
        );
    }

    /** The parent path of a path, `null` at the top. */
    private static function parentOf(string $path): ?string
    {
        $slash = strrpos($path, '/');

        return $slash === false ? null : substr($path, 0, $slash);
    }

    /** Builds a Laravel disk from `$config` and gives its Flysystem file system. */
    protected function disk(array $config): FilesystemOperator
    {
        $disk = Storage::build($config);
        if (! $disk instanceof FilesystemAdapter) {
            throw new Misconfigured(['cabinet could not build the file system of the connection']);
        }

        return $disk->getDriver();
    }

    /** Refuses a connector whose adapter package is not installed, with a way to install it. */
    protected function needs(string $class, string $package): void
    {
        if (! class_exists($class)) {
            throw new Misconfigured(["the `{$this->name()}` connector needs `{$package}`; run `composer require {$package}`"]);
        }
    }

    /** A credential as text, or `null` when it is missing or empty. */
    protected static function credentialText(array $credentials, string $key): ?string
    {
        $value = $credentials[$key] ?? null;
        if (! is_scalar($value)) {
            return null;
        }
        $text = trim((string) $value);

        return $text === '' ? null : $text;
    }

    /** A config value of a connection as text. */
    protected function configText(Connection $connection, string $key, string $default = ''): string
    {
        $value = $connection->config[$key] ?? null;

        return is_scalar($value) ? trim((string) $value) : $default;
    }

    /** A config value of a connection as a number. */
    protected function configNumber(Connection $connection, string $key, int $default): int
    {
        $value = $connection->config[$key] ?? null;

        return is_numeric($value) ? (int) $value : $default;
    }
}
