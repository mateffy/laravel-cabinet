<?php

namespace Cabinet\Connectors\Files;

use Cabinet\Connectors\ConnectorField;
use Cabinet\Models\Connection;
use League\Flysystem\Filesystem as Flysystem;
use League\Flysystem\FilesystemOperator;
use League\Flysystem\WebDAV\WebDAVAdapter;
use Sabre\DAV\Client;

/** Files on a WebDAV server, through Flysystem. */
final class Webdav extends Filesystem
{
    public function name(): string
    {
        return 'webdav';
    }

    public function label(): string
    {
        return 'WebDAV';
    }

    public function configFields(): array
    {
        return [
            ConnectorField::url('url', 'URL', true),
            ConnectorField::text('username', 'User name', true),
        ];
    }

    public function credentialsFields(): array
    {
        return [ConnectorField::password('password', 'Password', true)];
    }

    protected function build(Connection $connection): FilesystemOperator
    {
        $this->needs('Sabre\DAV\Client', 'league/flysystem-webdav');
        $credentials = $this->credentials($connection);
        $client = new Client([
            'baseUri' => $this->configText($connection, 'url'),
            'userName' => $this->configText($connection, 'username'),
            'password' => self::credentialText($credentials, 'password') ?? '',
        ]);

        return new Flysystem(new WebDAVAdapter($client));
    }
}
