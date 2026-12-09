<?php

namespace Cabinet\Http\Controllers;

use Cabinet\Action;
use Cabinet\Cabinet;
use Cabinet\Http\Access;
use Cabinet\Http\Files;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

/** Serving image variants. */
final class VariantController
{
    /**
     * `GET /entries/{id}/variants/{variant}`: the variant, made on the first request by a
     * transformer that works in the app, or a redirect to where it is.
     */
    public function show(Request $request, string $id, string $variant): Response
    {
        $entry = Entry::findOrFailById($id);
        Access::check($request->user(), Action::View, $entry->folderPath(), $entry);
        $cabinet = app(Cabinet::class);
        $cabinet->spec($variant);
        if ($cabinet->transformerInstance()?->makesFiles() && $entry->kind === Kind::Image && $entry->hasBytes()) {
            $made = $entry->makeVariant($variant);
            if ($made !== null) {
                return Files::inline($entry, $made['path'], "{$variant}-{$entry->name}", $made['mime']);
            }
        }
        $url = $entry->url($variant);
        if ($url !== null && ! str_contains($url, "/variants/{$variant}")) {
            return redirect()->to($url);
        }
        $original = $entry->originalUrl();
        abort_if($original === null, 404);

        return redirect()->to($original);
    }
}
