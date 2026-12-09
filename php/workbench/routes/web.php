<?php

use Cabinet\Models\Entry;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Route;
use Workbench\App\Contact;

/**
 * The test routes of the end-to-end app. They are small on purpose: the package's routes are the
 * ones under test. These make a contact, read one back, and attach or detach a reference, which
 * the HTTP API has no route for.
 */
Route::get('/_test/ping', fn () => response()->json(['ok' => true]));

Route::post('/_test/contacts', function (Request $request) {
    $input = $request->validate(['id' => ['required', 'string'], 'name' => ['required', 'string']]);
    $contact = Contact::query()->firstOrCreate(['id' => $input['id']], ['name' => $input['name']]);

    return response()->json(['id' => $contact->id, 'name' => $contact->name], 201);
});

Route::get('/_test/contacts/{id}', fn (string $id) => Contact::query()->findOrFail($id));

Route::post('/_test/references', function (Request $request) {
    $input = $request->validate([
        'contact' => ['required', 'string'],
        'role' => ['required', 'string'],
        'entry' => ['required', 'string'],
        'detach' => ['nullable', 'boolean'],
    ]);
    $contact = Contact::query()->findOrFail($input['contact']);
    $entry = Entry::findOrFailById($input['entry']);
    $role = $contact->references($input['role']);
    if ($input['detach'] ?? false) {
        $role->detach($entry);
    } else {
        $role->attach($entry);
    }

    return response()->noContent();
});
