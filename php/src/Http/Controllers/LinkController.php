<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Contents;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Adding links: anything that a registered source recognizes. */
final class LinkController
{
    /** `POST /links`: adds `{ folder, url, name? }`, such as a YouTube link or a `spotify:` URI. */
    public function store(Request $request): JsonResponse
    {
        $input = $request->validate(['folder' => ['nullable', 'string'], 'url' => ['required', 'string'], 'name' => ['nullable', 'string']]);
        $folder = FolderPath::parse($input['folder'] ?? '');
        Access::check($request->user(), Action::Create, $folder);
        $added = Folder::at($folder)->add(Contents::url($input['url'], $input['name'] ?? null));

        return Respond::json(['entry' => $added->entry->data(), 'replaced' => $added->replaced], 201);
    }
}
