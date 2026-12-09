<?php

namespace Cabinet\Connectors;

/** A connector that tells `GET /connectors` what the connect form asks for. */
interface HasFields
{
    /** The label that the browser shows, such as `Microsoft 365`. */
    public function label(): string;

    /** @return list<ConnectorField> */
    public function configFields(): array;

    /** @return list<ConnectorField> */
    public function credentialsFields(): array;
}
