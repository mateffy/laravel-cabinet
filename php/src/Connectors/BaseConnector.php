<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Connection;
use Cabinet\Support\Enums;

/** A connector with the defaults of the optional methods and of `HasFields`. */
abstract class BaseConnector implements Connector, HasFields
{
    /** @return list<Capability> */
    public function capabilities(): array
    {
        return [];
    }

    public function label(): string
    {
        return Enums::titleCase($this->name());
    }

    /** @return list<ConnectorField> */
    public function configFields(): array
    {
        return [];
    }

    /** @return list<ConnectorField> */
    public function credentialsFields(): array
    {
        return [];
    }

    /**
     * The credentials of the connection. An expired OAuth token is refreshed, and the new
     * credentials are stored, as specification section 9.2 says.
     *
     * @return array<string, mixed>
     */
    protected function credentials(Connection $connection): array
    {
        $credentials = $connection->credentials();
        if (! $this instanceof SupportsOauth || ! $this->expired($credentials)) {
            return $credentials;
        }
        $refreshed = $this->refresh($credentials);
        if ($refreshed !== null) {
            $connection->putCredentials($refreshed);

            return $refreshed;
        }

        return $credentials;
    }
}
