<?php

namespace Cabinet\Connectors\Files;

use Cabinet\Connectors\ConnectorField;
use Cabinet\Models\Connection;
use League\Flysystem\FilesystemOperator;

/** Files on an FTP server, through Flysystem. */
final class Ftp extends Filesystem
{
    public function name(): string
    {
        return 'ftp';
    }

    public function label(): string
    {
        return 'FTP';
    }

    public function configFields(): array
    {
        return [
            ConnectorField::text('host', 'Host', true),
            ConnectorField::number('port', 'Port'),
            ConnectorField::text('username', 'User name', true),
            ConnectorField::text('root', 'Folder on the server'),
        ];
    }

    public function credentialsFields(): array
    {
        return [ConnectorField::password('password', 'Password', true)];
    }

    protected function build(Connection $connection): FilesystemOperator
    {
        $this->needs('League\Flysystem\Ftp\FtpAdapter', 'league/flysystem-ftp');
        $credentials = $this->credentials($connection);

        return $this->disk([
            'driver' => 'ftp',
            'host' => $this->configText($connection, 'host'),
            'port' => $this->configNumber($connection, 'port', 21),
            'username' => $this->configText($connection, 'username'),
            'password' => self::credentialText($credentials, 'password'),
            'root' => trim($this->configText($connection, 'root'), '/'),
            'passive' => true,
            'ssl' => false,
            'timeout' => 30,
        ]);
    }
}
