<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Folder;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Http\Respond;
use Cabinet\Models\Entry;
use Cabinet\Models\Reference;
use Cabinet\Role;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Http\Response;

/** Uploading, showing, renaming, moving, reordering and deleting entries. */
final class EntryController
{
    /** `POST /entries`: uploads `file` into `folder`. */
    public function store(Request $request): JsonResponse
    {
        $input = $request->validate([
            'folder' => ['nullable', 'string'],
            'file' => ['required', 'file', 'max:'.((int) config('cabinet.max_upload_megabytes', 100) * 1024)],
        ]);
        $folder = FolderPath::parse($input['folder'] ?? '');
        Access::check($request->user(), Action::Create, $folder);
        $added = Folder::at($folder)->add(\Cabinet\Contents::upload($request->file('file')));

        return Respond::json(['entry' => $added->entry->data(), 'replaced' => $added->replaced], 201);
    }

    /** `GET /entries/{id}`: the entry, and the references of models to it. */
    public function show(Request $request, string $id): JsonResponse
    {
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        $references = $entry->references()->orderBy('model_type')->orderBy('model_key')->orderBy('role')->get();

        return Respond::json([
            'entry' => $entry->data(),
            'references' => $references->map(fn (Reference $reference) => Role::data($reference))->all(),
        ]);
    }

    /** `PATCH /entries/{id}`: renames `{ name }`, moves `{ folder }` or `{ to_root: true }`, or reorders `{ position }`. */
    public function update(Request $request, string $id): JsonResponse
    {
        $input = $request->validate([
            'name' => ['nullable', 'string'],
            'folder' => ['nullable', 'string'],
            'to_root' => ['nullable', 'boolean'],
            'position' => ['nullable', 'integer'],
        ]);
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::Update, $entry->folderPath(), $entry);
        $folder = null;
        if (isset($input['folder']) || ($input['to_root'] ?? false)) {
            $folder = FolderPath::parse($input['folder'] ?? '');
            Access::check($request->user(), Action::Create, $folder, $entry);
        }
        $entry->change(
            name: isset($input['name']) ? FolderPath::checkName($input['name']) : null,
            folder: $folder,
            position: isset($input['position']) ? (int) $input['position'] : null,
        );

        return Respond::json($entry->data());
    }

    /** `DELETE /entries/{id}`: 204, or 409 when a reference restricts it. */
    public function destroy(Request $request, string $id): Response
    {
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::Delete, $entry->folderPath(), $entry);
        $entry->delete();

        return response()->noContent();
    }
}
