<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Connectors\Credentials;
use Cabinet\Connectors\SyncPolicy;
use Cabinet\Facades\Cabinet;
use Cabinet\Models\Connection;

/** Helpers for the connector tests: a fake connector and a connection row. */
trait HasConnections
{
    protected FakeConnector $fake;

    /** Registers the fake connector and gives it back. */
    protected function fakeConnector(): FakeConnector
    {
        $this->fake = new FakeConnector;
        Cabinet::connector($this->fake);

        return $this->fake;
    }

    /** @param  array<string, mixed>  $config  @param  array<string, mixed>|null  $credentials */
    protected function connection(
        string $mount = 'connections/marketing',
        string $connector = 'fake',
        array $config = [],
        ?array $credentials = null,
        ?array $rules = null,
        ?array $policy = null,
        string $name = 'Marketing',
    ): Connection {
        return Connection::query()->create([
            'connector' => $connector,
            'name' => $name,
            'mount' => $mount,
            'config' => $config,
            'credentials' => $credentials === null ? null : Credentials::encrypt($credentials),
            'rules' => $rules,
            'policy' => $policy ?? SyncPolicy::default()->toArray(),
            'state' => 'active',
        ]);
    }
}
