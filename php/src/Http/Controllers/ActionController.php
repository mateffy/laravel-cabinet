<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Cabinet;
use Cabinet\Exceptions\UnknownAction;
use Cabinet\Http\Respond;
use Cabinet\Models\Entry;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Running server actions. */
final class ActionController
{
    /** `POST /actions/{action}`: runs the action on `{ entries: [id…], input? }`. */
    public function store(Request $request, string $action): JsonResponse
    {
        $input = $request->validate([
            'entries' => ['present', 'array'],
            'entries.*' => ['string'],
            'input' => ['nullable', 'array'],
        ]);
        $serverAction = app(Cabinet::class)->serverAction($action) ?? throw new UnknownAction($action);
        $ids = array_values(array_unique($input['entries']));
        $found = Entry::query()->whereIn('id', $ids)->get()->keyBy('id');
        $entries = new Collection(array_values(array_filter(array_map(fn (string $id) => $found[$id] ?? null, $ids))));

        return Respond::json($serverAction->run($entries, $input['input'] ?? [], $request->user())->toArray());
    }
}
