<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Http\Access;
use Cabinet\Http\Files;
use Cabinet\Models\Entry;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/** Serving files as downloads. */
final class DownloadController
{
    /** `GET /entries/{id}/download`: the file, as an attachment with the name of the entry. */
    public function show(Request $request, string $id): Response
    {
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        if (! $entry->hasBytes()) {
            throw new EntryNotFound($id);
        }

        return Files::download($entry, (string) $entry->path, $entry->name);
    }
}
