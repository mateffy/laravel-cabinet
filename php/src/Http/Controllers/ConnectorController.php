<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Cabinet;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\Connector;
use Cabinet\Connectors\ConnectorField;
use Cabinet\Connectors\HasFields;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Support\Enums;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** The connectors that the connect form of the browser can use. */
final class ConnectorController
{
    /** `GET /connectors`: the name, label, capabilities and fields of each connector. */
    public function index(Request $request): JsonResponse
    {
        Access::check($request->user(), Action::View, FolderPath::root());

        return Respond::json(array_values(array_map(
            fn (Connector $connector) => self::info($connector),
            app(Cabinet::class)->connectors(),
        )));
    }

    /** A connector as the HTTP API gives it: `ConnectorInfo`. */
    public static function info(Connector $connector): array
    {
        $fields = $connector instanceof HasFields ? $connector : null;

        return [
            'name' => $connector->name(),
            'label' => $fields?->label() ?? Enums::titleCase($connector->name()),
            'oauth' => in_array(Capability::Oauth, $connector->capabilities(), true),
            'capabilities' => array_map(fn (Capability $capability) => $capability->value, $connector->capabilities()),
            'config' => array_map(fn (ConnectorField $field) => $field->toArray(), $fields?->configFields() ?? []),
            'credentials' => array_map(fn (ConnectorField $field) => $field->toArray(), $fields?->credentialsFields() ?? []),
        ];
    }
}
