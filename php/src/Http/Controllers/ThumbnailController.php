<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Connectors\Remote;
use Cabinet\Exceptions\ConnectionNotFound;
use Cabinet\Exceptions\RemoteItemNotFound;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Models\Connection;
use Illuminate\Http\Request;
use Illuminate\Http\Response;

/** The thumbnail of a remote item, through the connection. */
final class ThumbnailController
{
    /** `GET /connections/{id}/thumbnails/{item}?size=`: the bytes of a thumbnail. */
    public function show(Request $request, string $id, string $item): Response
    {
        $connection = Connection::query()->find($id) ?? throw new ConnectionNotFound($id);
        Access::check($request->user(), Action::View, $connection->mountPath(), connection: $connection);
        $size = max(16, min(1024, (int) $request->query('size', '128')));
        $thumbnail = app(Remote::class)->thumbnail($connection, $item, $size);
        if ($thumbnail === null) {
            throw new RemoteItemNotFound($item);
        }

        return response($thumbnail->bytes, 200, [
            'Content-Type' => $thumbnail->mime,
            'Cache-Control' => 'private, max-age=86400',
        ]);
    }
}
