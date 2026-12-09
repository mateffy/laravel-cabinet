<?php

namespace Cabinet\Connectors\Files;

use Cabinet\Connectors\ConnectorField;
use Cabinet\Models\Connection;
use League\Flysystem\FilesystemOperator;

/** Files in an Amazon S3 bucket, through Flysystem. */
final class S3 extends Filesystem
{
    public function name(): string
    {
        return 's3';
    }

    public function label(): string
    {
        return 'Amazon S3';
    }

    public function configFields(): array
    {
        return [
            ConnectorField::text('bucket', 'Bucket', true),
            ConnectorField::text('region', 'Region', true),
            ConnectorField::url('endpoint', 'Endpoint'),
            ConnectorField::text('root', 'Prefix'),
        ];
    }

    public function credentialsFields(): array
    {
        return [
            ConnectorField::text('key', 'Access key ID', true),
            ConnectorField::password('secret', 'Secret access key', true),
        ];
    }

    protected function build(Connection $connection): FilesystemOperator
    {
        $this->needs('League\Flysystem\AwsS3V3\AwsS3V3Adapter', 'league/flysystem-aws-s3-v3');
        $credentials = $this->credentials($connection);
        $endpoint = $this->configText($connection, 'endpoint');

        return $this->disk([
            'driver' => 's3',
            'key' => self::credentialText($credentials, 'key'),
            'secret' => self::credentialText($credentials, 'secret'),
            'region' => $this->configText($connection, 'region', 'us-east-1'),
            'bucket' => $this->configText($connection, 'bucket'),
            'endpoint' => $endpoint === '' ? null : $endpoint,
            'root' => trim($this->configText($connection, 'root'), '/'),
            'use_path_style_endpoint' => $endpoint !== '',
            'throw' => true,
        ]);
    }
}
