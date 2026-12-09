<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Exceptions\FixedFolder;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Listing;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Http\Response;

/** Listing, creating, renaming, moving and deleting folders. */
final class FolderController
{
    /** `GET /folders?path=…&search=…`: what the folder holds. */
    public function show(Request $request): JsonResponse
    {
        $request->validate(['path' => ['nullable', 'string'], 'search' => ['nullable', 'string'], 'cursor' => ['nullable', 'string']]);
        $path = FolderPath::parse((string) $request->query('path', ''));
        Access::check($request->user(), Action::View, $path);

        return Respond::json(Listing::of($path, $request->query('search'), $request->query('cursor')));
    }

    /** `POST /folders`: creates the user folder `{ parent, name }`. */
    public function store(Request $request): JsonResponse
    {
        $input = $request->validate(['parent' => ['nullable', 'string'], 'name' => ['required', 'string']]);
        $parent = FolderPath::parse($input['parent'] ?? '');
        Access::check($request->user(), Action::Create, $parent);
        $folder = Folder::at($parent)->create($input['name']);

        return Respond::json(Listing::info($folder->path()), 201);
    }

    /** `PATCH /folders`: renames `{ path, name }` or moves `{ path, parent }` a user folder. */
    public function update(Request $request): JsonResponse
    {
        $input = $request->validate(['path' => ['required', 'string'], 'name' => ['nullable', 'string'], 'parent' => ['nullable', 'string']]);
        $path = FolderPath::parse($input['path']);
        Access::check($request->user(), Action::Update, $path);
        $folder = Folder::at($path);
        if (isset($input['parent']) || ! isset($input['name'])) {
            $parent = FolderPath::parse($input['parent'] ?? '');
            Access::check($request->user(), Action::Create, $parent);
            $folder->moveTo($parent);
        }
        if (isset($input['name'])) {
            $folder->rename($input['name']);
        }

        return Respond::json(Listing::info($folder->path()));
    }

    /** `DELETE /folders`: deletes the user folder `{ path }` and everything in it. */
    public function destroy(Request $request): Response
    {
        $request->validate(['path' => ['nullable', 'string']]);
        $path = FolderPath::parse((string) $request->input('path', ''));
        if ($path->isRoot()) {
            throw new FixedFolder('');
        }
        Access::check($request->user(), Action::Delete, $path);
        Folder::at($path)->delete();

        return response()->noContent();
    }
}
