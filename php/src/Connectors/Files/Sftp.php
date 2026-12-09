<?php

namespace Cabinet\Connectors\Files;

use Cabinet\Connectors\ConnectorField;
use Cabinet\Models\Connection;
use League\Flysystem\FilesystemOperator;

/** Files on an SFTP server, through Flysystem. */
final class Sftp extends Filesystem
{
    public function name(): string
    {
        return 'sftp';
    }

    public function label(): string
    {
        return 'SFTP';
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
        return [
            ConnectorField::password('password', 'Password'),
            ConnectorField::textarea('private_key', 'Private key'),
        ];
    }

    protected function build(Connection $connection): FilesystemOperator
    {
        $this->needs('League\Flysystem\PhpseclibV3\SftpAdapter', 'league/flysystem-sftp-v3');
        $credentials = $this->credentials($connection);

        return $this->disk([
            'driver' => 'sftp',
            'host' => $this->configText($connection, 'host'),
            'port' => $this->configNumber($connection, 'port', 22),
            'username' => $this->configText($connection, 'username'),
            'password' => self::credentialText($credentials, 'password'),
            'privateKey' => self::credentialText($credentials, 'private_key'),
            'root' => trim($this->configText($connection, 'root'), '/'),
            'timeout' => 30,
        ]);
    }
}
