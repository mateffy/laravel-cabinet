<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Http\Access;
use Cabinet\Http\Files;
use Cabinet\Models\Entry;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/** Serving files inline. */
final class ContentController
{
    /** `GET /entries/{id}/content`: the file, inline. Types that could run scripts go as plain bytes. */
    public function show(Request $request, string $id): Response
    {
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        if (! $entry->hasBytes()) {
            throw new EntryNotFound($id);
        }

        return Files::inline($entry, (string) $entry->path, $entry->name, Files::safeInlineType((string) $entry->mime));
    }
}
