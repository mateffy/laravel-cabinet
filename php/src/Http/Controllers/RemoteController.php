<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Connectors\Remote;
use Cabinet\Exceptions\ConnectionNotFound;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Models\Connection;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Using a remote file: it becomes an entry that cabinet copies. */
final class RemoteController
{
    /** `POST /remote-entries`: makes an entry of a remote file, or gives the one that exists. */
    public function store(Request $request): JsonResponse
    {
        $input = $request->validate([
            'connection' => ['required', 'string'],
            'item' => ['required', 'string'],
            'folder' => ['nullable', 'string'],
        ]);
        $connection = Connection::query()->find($input['connection']) ?? throw new ConnectionNotFound($input['connection']);
        $folder = isset($input['folder']) ? FolderPath::parse($input['folder']) : $connection->mountPath();
        Access::check($request->user(), Action::Create, $folder, connection: $connection);
        $remote = app(Remote::class);
        $existing = $remote->entryFor($connection, $input['item']);
        if ($existing !== null) {
            return Respond::json(['entry' => $existing->data(), 'replaced' => []], 201);
        }
        $added = $remote->use($connection, $input['item'], $folder);

        return Respond::json(['entry' => $added->entry->data(), 'replaced' => $added->replaced], 201);
    }
}
