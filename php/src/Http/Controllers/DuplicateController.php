<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Models\Entry;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Duplicating entries, with a copy of their bytes. */
final class DuplicateController
{
    /** `POST /entries/{id}/duplicates`: a duplicate in `{ folder }`, or in the folder of the entry. */
    public function store(Request $request, string $id): JsonResponse
    {
        $input = $request->validate(['folder' => ['nullable', 'string']]);
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        $folder = isset($input['folder']) ? FolderPath::parse($input['folder']) : $entry->folderPath();
        Access::check($request->user(), Action::Create, $folder);

        return Respond::json($entry->duplicateTo(Folder::at($folder))->data(), 201);
    }
}
